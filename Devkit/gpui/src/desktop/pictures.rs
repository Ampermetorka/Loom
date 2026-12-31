use super::{clipboard::file_path, dialog_rules::disallowed, workspace::{PATIENCE, worker}};
use icu_properties::{CodePointMapData, props::GeneralCategory};
use loom_win32_shell::Picture;
use safer_ffi::prelude::*;
use std::{
    cell::RefCell,
    collections::VecDeque,
    fs, iter,
    os::windows::fs::MetadataExt,
    sync::{Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};
use winsafe::{GetDriveType, HFILE, SHGetFileInfo, co};

const WORKERS: usize = 2;
const MAX_NATIVE_CALLS: usize = 2 * WORKERS;
const WAITING: usize = 256;
const TIMEOUT: Duration = Duration::from_secs(10);
const MAXIMUM_PIXELS: f64 = 1024.0;
const CACHE_ONLY: i32 = 0x18;
const EXTRACT: i32 = 0x09;
const DIRECTORY: u32 = 0x10;
const ELSEWHERE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;

type Reply = extern "C" fn(u32, LoomShellPicture, f64);

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomShellPicture {
    width: u32,
    height: u32,
}

struct Target {
    side: f64,
    scale: f64,
    pixels: i32,
}

impl Target {
    fn new(width: f64, height: f64, scale: f64) -> Option<Self> {
        [width, height, scale].into_iter().all(|value| value.is_finite() && value > 0.0).then(|| {
            let side = width.max(height);
            let pixels = (side * scale).min(MAXIMUM_PIXELS).ceil() as i32;
            Self { side, scale, pixels }
        })
    }

    fn fitted(self, picture: &Picture) -> f64 {
        self.scale.max(f64::from(picture.width.max(picture.height)) / self.side)
    }
}

#[derive(Clone, Copy)]
struct FileState {
    written: u64,
    size: u64,
    attributes: u32,
}

impl FileState {
    fn elsewhere(self) -> bool { self.attributes & ELSEWHERE != 0 }

    fn same_file(self, next: Self) -> bool {
        (self.attributes | next.attributes) & DIRECTORY == 0 && self.written == next.written && self.size == next.size
    }
}

type FileIdentity = (u32, u64, u64);

struct Snapshot {
    file: FileState,
    identity: Option<FileIdentity>,
}

impl Snapshot {
    fn capture(path: &str, state: impl FnOnce(&str) -> Option<FileState>, identity: impl FnOnce(&str) -> Option<FileIdentity>) -> Option<Self> {
        let file = state(path).filter(|file| file.attributes & DIRECTORY == 0)?;
        let identity = (!file.elsewhere()).then(|| identity(path)).flatten();
        Some(Self { file, identity })
    }
}

struct Input {
    number: u64,
    path: String,
    target: Target,
}

struct Request {
    input: Input,
    snapshot: Snapshot,
}

struct Running {
    number: u64,
    active: bool,
}

struct Workers(Vec<Running>);

impl Workers {
    fn active(&self) -> usize {
        self.0.iter().filter(|worker| worker.active).count()
    }

    fn available(&self) -> usize {
        (WORKERS - self.active()).min(MAX_NATIVE_CALLS - self.0.len())
    }

    fn begin(&mut self, number: u64) {
        self.0.push(Running { number, active: true });
    }

    fn expire(&mut self, number: u64) {
        if let Some(worker) = self.0.iter_mut().find(|worker| worker.number == number) {
            worker.active = false;
        }
    }

    fn end(&mut self, number: u64) {
        self.0.retain(|worker| worker.number != number);
    }
}

struct Pending {
    number: u64,
    id: u32,
    until: Instant,
    reply: Reply,
}

impl Pending {
    fn answer(self, picture: Option<Picture>, scale: f64) {
        (self.reply)(self.id, hold(picture), scale);
    }
}

struct Queue {
    incoming: VecDeque<Input>,
    waiting: VecDeque<Request>,
    preparing: Workers,
    running: Workers,
    next_number: u64,
    pending: VecDeque<Pending>,
    watching: bool,
}

impl Queue {
    const fn new() -> Self {
        Self {
            incoming: VecDeque::new(), waiting: VecDeque::new(), preparing: Workers(Vec::new()), running: Workers(Vec::new()),
            next_number: 0, pending: VecDeque::new(), watching: false,
        }
    }

    fn accept(&mut self, id: u32, path: String, target: Target, reply: Reply) -> bool {
        if self.pending.len() - self.running.active() >= WAITING + self.running.available() { return false; }
        let number = self.next_number;
        self.next_number += 1;
        self.pending.push_back(Pending { number, id, until: Instant::now() + TIMEOUT, reply });
        self.incoming.push_back(Input { number, path, target });
        true
    }

    fn submit(&mut self, id: u32, path: String, target: Target, reply: Reply) -> bool {
        if !self.watching {
            self.watching = thread::Builder::new().name("loom-thumbnail-timeouts".into()).spawn(watch).is_ok();
        }
        let accepted = self.watching && self.accept(id, path, target, reply);
        CHANGED.notify_all();
        accepted
    }

    fn next_input(&mut self) -> Option<Input> {
        let input = (self.preparing.available() > 0).then(|| self.incoming.pop_front()).flatten()?;
        self.preparing.begin(input.number);
        Some(input)
    }

    fn next_request(&mut self) -> Option<Request> {
        let request = (self.running.available() > 0).then(|| self.waiting.pop_front()).flatten()?;
        self.running.begin(request.input.number);
        Some(request)
    }

    fn start(&mut self, mut prepares: impl FnMut(Input) -> bool, mut serves: impl FnMut(Request) -> bool) -> Vec<Pending> {
        let mut failed = Vec::new();
        while let Some(input) = self.next_input() {
            let number = input.number;
            if !prepares(input) {
                self.preparing.end(number);
                failed.extend(self.take(number));
            }
        }
        while let Some(request) = self.next_request() {
            let number = request.input.number;
            if !serves(request) {
                self.running.end(number);
                failed.extend(self.take(number));
            }
        }
        failed
    }

    fn take(&mut self, number: u64) -> Option<Pending> {
        let index = self.pending.iter().position(|pending| pending.number == number)?;
        self.pending.remove(index)
    }

    fn active(&self, number: u64, now: Instant) -> bool {
        self.pending.iter().any(|pending| pending.number == number && pending.until > now)
    }

    fn expired(&mut self, now: Instant) -> Option<Pending> {
        let front = self.pending.front().filter(|pending| pending.until <= now)?;
        let number = front.number;
        self.preparing.expire(number);
        self.running.expire(number);
        self.incoming.retain(|input| input.number != number);
        self.waiting.retain(|request| request.input.number != number);
        self.pending.pop_front()
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static CHANGED: Condvar = Condvar::new();

thread_local! {
    static PIXELS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn queue() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn prepare(mut input: Input) {
    loop {
        let number = input.number;
        let active = || queue().active(number, Instant::now());
        let snapshot = Snapshot::capture(&input.path, |path| active().then(|| state(path)).flatten(), |path| active().then(|| identity(path)).flatten());
        let (pending, next) = {
            let mut queue = queue();
            queue.preparing.end(number);
            let pending = if let Some(snapshot) = snapshot && queue.active(number, Instant::now()) {
                queue.waiting.push_back(Request { input, snapshot });
                None
            } else {
                queue.take(number)
            };
            CHANGED.notify_all();
            (pending, queue.next_input())
        };
        if let Some(pending) = pending {
            pending.answer(None, 1.0);
        }
        let Some(next) = next else { return };
        input = next;
    }
}

fn settle(
    mut queue: MutexGuard<'_, Queue>, prepares: impl FnMut(Input) -> bool, serves: impl FnMut(Request) -> bool,
) -> Option<MutexGuard<'_, Queue>> {
    let now = Instant::now();
    let mut replies: Vec<_> = iter::from_fn(|| queue.expired(now)).collect();
    replies.extend(queue.start(prepares, serves));
    if replies.is_empty() { return Some(queue); }
    drop(queue);
    for pending in replies {
        pending.answer(None, 1.0);
    }
    None
}

fn watch() {
    let prepares = |input| thread::Builder::new().name("loom-thumbnail-files".into()).spawn(move || prepare(input)).is_ok();
    loop {
        let Some(mut queue) = settle(queue(), prepares, |request| worker(move || serve(request))) else { continue };
        let Some(front) = queue.pending.front() else {
            queue.watching = false;
            CHANGED.notify_all();
            return;
        };
        let wait = front.until.saturating_duration_since(Instant::now());
        drop(CHANGED.wait_timeout(queue, wait));
    }
}

fn serve(mut request: Request) {
    loop {
        let Request { input: Input { number, path, target }, snapshot } = request;
        #[cfg(test)]
        let pause = tests::take_pause(&path);
        let native = |path: &str, side, flags| {
            #[cfg(test)]
            if flags == CACHE_ONLY && let Some(pause) = &pause { pause.wait(); }
            native_thumbnail(path, side, flags)
        };
        let picture = find_thumbnail(&path, target.pixels, snapshot, || queue().active(number, Instant::now()), state, identity, native);
        let (pending, next) = {
            let mut queue = queue();
            queue.running.end(number);
            CHANGED.notify_all();
            (queue.take(number), queue.next_request())
        };
        if let Some(pending) = pending {
            let picture = picture.filter(|_| pending.until > Instant::now());
            let scale = picture.as_ref().map_or(1.0, |picture| target.fitted(picture));
            pending.answer(picture, scale);
        }
        let Some(next) = next else { return };
        request = next;
    }
}

fn hold(picture: Option<Picture>) -> LoomShellPicture {
    let Picture { width, height, pixels } = picture.unwrap_or_default();
    PIXELS.set(pixels);
    LoomShellPicture { width, height }
}

pub(super) fn local_item(path: &str) -> bool {
    let Some((root, name)) = path.split_at_checked(3) else { return false };
    root.as_bytes()[0].is_ascii_alphabetic() && root.ends_with(r":\")
        && !name.is_empty() && path.encode_utf16().count() < 32768
        && name.split('\\').all(|part| {
            let stem = part.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
            let port = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT"));
            !part.is_empty() && !part.ends_with(['.', ' ']) && !part.contains(['<', '>', ':', '"', '|', '?', '*', '/'])
                && !part.bytes().any(|byte| byte < 32 || byte == 127)
                && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
                && !port.is_some_and(|number| matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
        })
}

fn state(path: &str) -> Option<FileState> {
    if GetDriveType(path.get(..3)) == co::DRIVE::REMOTE { return None; }
    let details = fs::symlink_metadata(path).ok()?;
    Some(FileState { written: details.last_write_time(), size: details.file_size(), attributes: details.file_attributes() })
}

fn identity(path: &str) -> Option<FileIdentity> {
    let sharing = co::FILE_SHARE::READ | co::FILE_SHARE::WRITE | co::FILE_SHARE::DELETE;
    let flags = co::FILE_FLAG::BACKUP_SEMANTICS | co::FILE_FLAG::OPEN_NO_RECALL;
    let (handle, _) = HFILE::CreateFile(path, co::GENERIC::default(), Some(sharing), None, co::DISPOSITION::OPEN_EXISTING,
        co::FILE_ATTRIBUTE::default(), Some(flags), None, None).ok()?;
    let info = handle.GetFileInformationByHandle().ok()?;
    (handle.GetFileType().ok()? == co::FILE_TYPE::DISK && info.dwFileAttributes.raw() & (DIRECTORY | ELSEWHERE) == 0)
        .then(|| (info.dwVolumeSerialNumber, info.nFileIndex(), info.ftLastWriteTime.into()))
}

fn native_thumbnail(path: &str, side: i32, flags: i32) -> Option<Picture> {
    loom_win32_shell::thumbnail(path, side, flags).ok()
}

fn find_thumbnail(
    path: &str, side: i32, snapshot: Snapshot, active: impl Fn() -> bool,
    state: impl Fn(&str) -> Option<FileState>, identity: impl Fn(&str) -> Option<FileIdentity>,
    native: impl Fn(&str, i32, i32) -> Option<Picture>,
) -> Option<Picture> {
    let Snapshot { file: first, identity: original } = snapshot;
    let same = |current: FileState| {
        active() && first.same_file(current) && (first.elsewhere() || {
            let found = (!current.elsewhere()).then(|| identity(path)).flatten();
            found == original
        })
    };
    let cache = active().then(|| native(path, side, CACHE_ONLY)).flatten();
    let cached = cache.filter(|picture| first.elsewhere() || picture.width.max(picture.height) >= side as u32);
    let picture = if cached.is_some() || first.elsewhere() {
        cached
    } else {
        let current = active().then(|| state(path)).flatten()?;
        if current.elsewhere() || !same(current) || !active() { return None; }
        native(path, side, EXTRACT)
    }?;
    let final_state = active().then(|| state(path)).flatten()?;
    (same(final_state) && active()).then_some(picture)
}

fn icon_side(width: f64, height: f64) -> Option<u32> {
    let edge = width.max(height);
    let is_drawn = width > 0. && height > 0. && edge.is_finite();
    is_drawn.then(|| [16, 32, 48].into_iter().find(|side| edge <= f64::from(*side)).unwrap_or(256))
}

fn icon_item(path: &str) -> Option<String> {
    let path = path.replace('/', r"\");
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    let item = path.strip_suffix('\\').unwrap_or(path);
    local_item(item).then(|| item.to_owned())
}

fn icon_type(extension: &str) -> Option<String> {
    let category = CodePointMapData::<GeneralCategory>::new();
    let is_unfit = |letter: char| letter == '.' || letter.is_whitespace() || disallowed(letter) || category.get(letter) == GeneralCategory::Format;
    let name = extension.strip_prefix('.').unwrap_or(extension).to_lowercase();
    (!name.is_empty() && name.encode_utf16().count() < 255 && !name.contains(is_unfit)).then(|| format!("file.{name}"))
}

fn icon(item: Option<String>, flags: co::SHGFI, side: Option<u32>) -> LoomShellPicture {
    let picture = item.zip(side).and_then(|(item, side)| {
        let (send, answer) = mpsc::channel();
        worker(move || {
            let found = SHGetFileInfo(&item, co::FILE_ATTRIBUTE::NORMAL, co::SHGFI::SYSICONINDEX | flags).ok();
            _ = send.send(found.and_then(|(_, found)| loom_win32_shell::icon(found.iIcon, side).ok()));
        });
        answer.recv_timeout(PATIENCE).ok().flatten()
    });
    hold(picture)
}

#[ffi_export]
pub fn loom_shell_file_icon(path: char_p::Ref<'_>, width: f64, height: f64) -> LoomShellPicture {
    icon(icon_item(path.to_str()), co::SHGFI::default(), icon_side(width, height))
}

#[ffi_export]
pub fn loom_shell_type_icon(extension: char_p::Ref<'_>, width: f64, height: f64) -> LoomShellPicture {
    icon(icon_type(extension.to_str()), co::SHGFI::USEFILEATTRIBUTES, icon_side(width, height))
}

fn thumbnail_path(address: &str) -> Option<String> {
    if let Some(authority) = address.get(5..).and_then(|rest| rest.strip_prefix("//"))
        .and_then(|rest| rest.split('/').next())
        && authority.contains(['@', ':'])
    {
        return None;
    }
    file_path(address.as_bytes()).filter(|path| local_item(path))
}

#[ffi_export]
pub fn loom_thumbnail_start(id: u32, address: char_p::Ref<'_>, width: f64, height: f64, scale: f64, reply: Reply) {
    if let Some(target) = Target::new(width, height, scale)
        && let Some(path) = thumbnail_path(address.to_str())
        && queue().submit(id, path, target, reply)
    {
        return;
    }
    reply(id, LoomShellPicture::default(), 1.0);
}

#[ffi_export]
pub fn loom_shell_picture_read(mut bytes: c_slice::Mut<'_, u8>) -> bool {
    let pixels = PIXELS.take();
    let fits = pixels.len() == bytes.len();
    if fits {
        bytes.copy_from_slice(&pixels);
    }
    fits
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::{env, path::PathBuf, process, sync::Once};
    use winsafe::{CoCreateInstance, IPersistFile, IShellLink, IUnknown, SetFileAttributes, prelude::*};

    const ONLY: i32 = 0x08;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = env::temp_dir().join(format!("loom-{}-{name}", process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self, name: &str) -> String {
            self.0.join(name).to_str().unwrap().to_owned()
        }

        fn picture(&self, name: &str, width: u32, height: u32) -> String {
            let path = self.path(name);
            let color = |_, y| if y < height / 2 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 128]) };
            RgbaImage::from_fn(width, height, color).save(&path).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn shell<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        let (send, done) = mpsc::channel();
        assert!(worker(move || send.send(work()).unwrap()));
        done.recv().unwrap()
    }

    fn sample_thumbnail(
        path: &str, side: i32, state: impl Fn(&str) -> Option<FileState>,
        identity: impl Fn(&str) -> Option<FileIdentity>, native: impl Fn(&str, i32, i32) -> Option<Picture>,
    ) -> Option<Picture> {
        let snapshot = Snapshot::capture(path, &state, &identity)?;
        find_thumbnail(path, side, snapshot, || true, state, identity, native)
    }

    fn made(path: &str, side: i32, flags: i32) -> Option<Picture> {
        let path = path.to_owned();
        shell(move || native_thumbnail(&path, side, flags))
    }

    fn drawn(path: &str, side: u32) -> Picture {
        static LIST: Once = Once::new();
        let path = path.to_owned();
        shell(move || {
            let index = |path: &str| SHGetFileInfo(path, co::FILE_ATTRIBUTE::NORMAL, co::SHGFI::SYSICONINDEX).map(|(_, found)| found.iIcon);
            LIST.call_once(|| while index(r"C:\Windows").is_err() {});
            loom_win32_shell::icon(index(&path).unwrap(), side).unwrap()
        })
    }

    fn ends(picture: &Picture) -> Vec<u8> {
        [&picture.pixels[..4], &picture.pixels[picture.pixels.len() - 4..]].concat()
    }

    #[test]
    fn a_thumbnail_is_upright_premultiplied_and_no_larger_than_asked() {
        let folder = Folder::new("thumbnails");
        let (clear, solid) = (folder.picture("Отчёт #1.png", 200, 100), folder.path("東京.bmp"));
        let header = [15054, 0, 54, 40, 100, 50, 1 | 24 << 16, 0, 0, 0, 0, 0, 0].iter().copied().flat_map(u32::to_le_bytes);
        let rows = [[255, 0, 0].repeat(100 * 25), [0, 0, 255].repeat(100 * 25)].concat();
        fs::write(&solid, b"BM".iter().copied().chain(header).chain(rows).collect::<Vec<_>>()).unwrap();
        for (path, last, width) in [(clear, [0, 0, 128, 128], 200), (solid, [0, 0, 255, 255], 100)] {
            for side in [16, 64, 100, 1024] {
                let picture = made(&path, side, ONLY).unwrap();
                assert_eq!((picture.width, picture.height), (width.min(side as u32), width.min(side as u32) / 2), "{path} {side}");
                let ends = ends(&picture);
                let near = ends.iter().zip([[255, 0, 0, 255], last].concat()).all(|(channel, expected)| channel.abs_diff(expected) <= 2);
                assert!(near, "{path} {side} {ends:?}");
            }
        }
    }

    #[test]
    fn a_small_cached_thumbnail_is_enough_only_for_a_file_that_is_elsewhere() {
        let folder = Folder::new("cached");
        let path = folder.picture("a.png", 1000, 500);
        assert!(made(&path, 64, CACHE_ONLY).is_none());
        assert_eq!(made(&path, 64, ONLY).unwrap().width, 64);
        assert_eq!(made(&path, 64, CACHE_ONLY).unwrap().width, 64);
        let check = || {
            let path = path.clone();
            shell(move || {
                let extracted = std::cell::Cell::new(false);
                let picture = sample_thumbnail(&path, 256, state, identity, |path, side, flags| {
                    if flags == EXTRACT {
                        extracted.set(true);
                        return None;
                    }
                    native_thumbnail(path, side, flags)
                });
                (picture.map(|picture| picture.width), extracted.get())
            })
        };
        assert_eq!(check(), (None, true));
        SetFileAttributes(&path, co::FILE_ATTRIBUTE::OFFLINE).unwrap();
        let (width, extracted) = check();
        assert!(width.is_some_and(|width| (64..256).contains(&width)));
        assert!(!extracted);
    }

    #[test]
    fn a_text_a_missing_file_and_a_shortcut_have_no_thumbnail() {
        let folder = Folder::new("without");
        let (picture, shortcut, text) = (folder.picture("a.png", 64, 64), folder.path("a.lnk"), folder.path("a.txt"));
        fs::write(&text, "text").unwrap();
        let target = shortcut.clone();
        shell(move || {
            let link = CoCreateInstance::<IShellLink>(&co::CLSID::ShellLink, None::<&IUnknown>, co::CLSCTX::INPROC_SERVER).unwrap();
            link.SetPath(&picture).unwrap();
            link.QueryInterface::<IPersistFile>().unwrap().Save(Some(&target), true).unwrap();
        });
        for path in [text, shortcut, folder.path("missing.png")] {
            assert!(made(&path, 64, ONLY).is_none(), "{path}");
        }
    }

    #[test]
    fn large_icons_have_the_size_of_their_list() {
        let folder = Folder::new("icons");
        let text = folder.path("текст.txt");
        fs::write(&text, "text").unwrap();
        for path in [&text, folder.0.to_str().unwrap(), r"C:\Windows\explorer.exe"] {
            for side in [48, 256] {
                let picture = drawn(path, side);
                assert_eq!((picture.width, picture.height), (side, side), "{path}");
                let alpha = || picture.pixels.iter().skip(3).step_by(4);
                assert!(alpha().any(|alpha| *alpha == 255) && alpha().any(|alpha| *alpha == 0), "{path} {side}");
                assert!(picture.pixels.chunks_exact(4).all(|pixel| pixel[..3].iter().all(|channel| *channel <= pixel[3])), "{path} {side}");
            }
        }
        let small = drawn(&folder.picture("small.ico", 48, 48), 256);
        assert_eq!((small.width, ends(&small)), (48, vec![255, 0, 0, 255, 0, 0, 128, 128]));
        assert!(shell(|| loom_win32_shell::icon(-1, 48).is_err()));
    }

    #[test]
    fn an_icon_comes_from_the_smallest_list_that_is_large_enough() {
        let sides = [1., 16., 16.5, 32., 33., 48., 49., 512.].map(|edge| icon_side(10., edge));
        assert_eq!(sides, [16, 16, 32, 32, 48, 48, 256, 256].map(Some));
        assert_eq!((icon_side(40., 20.), icon_side(20., 40.)), (Some(48), Some(48)));
        for edge in [0., -1., f64::NAN, f64::INFINITY] {
            assert_eq!((icon_side(16., edge), icon_side(edge, 16.)), (None, None), "{edge}");
        }
    }

    #[test]
    fn only_local_files_and_folders_have_icons() {
        for (path, item) in [
            (r"C:\a.txt", r"C:\a.txt"),
            (r"C:\Docs\", r"C:\Docs"),
            ("C:/Docs/a.txt", r"C:\Docs\a.txt"),
            (r"\\?\C:\Docs", r"C:\Docs"),
            ("C:\\\u{301}NUL.txt", "C:\\\u{301}NUL.txt"),
            (r"C:\COM四.txt", r"C:\COM四.txt"),
            (r"C:\LPT④.txt", r"C:\LPT④.txt"),
            (r"C:\COM١.txt", r"C:\COM١.txt"),
        ] {
            assert_eq!(icon_item(path).as_deref(), Some(item));
        }
        for path in [
            "", "relative", r"C:\", r"\\host\share\a", r"\\?\UNC\host\share\a", r"C:\a:stream", r"C:\NUL.pdf", r"C:\COM1", r"C:\com9.txt", r"C:\LPT².txt",
            r"C:\CONIN$", r"C:\conout$.txt", "C:\\a\n", "C:\\Docs\\a\u{7f}b.html", "C:\\bad.\\\u{301}photo.jpg",
        ] {
            assert_eq!(icon_item(path), None, "{path:?}");
        }
    }

    #[test]
    fn a_type_is_a_plain_extension_in_any_case() {
        for (extension, item) in [(".PdF", "file.pdf"), ("PDF", "file.pdf"), ("\u{301}PDF", "file.\u{301}pdf"), (".\u{301}PDF", "file.\u{301}pdf")] {
            assert_eq!(icon_type(extension).as_deref(), Some(item));
        }
        assert!(icon_type(&"z".repeat(254)).is_some());
        for extension in ["", ".", "..txt", "a/b", r"a\b", "a:b", "a*", "a b", "a\u{a0}b", "a\u{202e}b", "a\n", &"z".repeat(255)] {
            assert_eq!(icon_type(extension), None, "{extension:?}");
        }
    }

    #[test]
    fn files_folders_and_types_have_icons_of_every_size() {
        let folder = Folder::new("types");
        let text = folder.path("текст.txt");
        fs::write(&text, "text").unwrap();
        drawn(&text, 48);
        let [text, own] = [text, folder.0.to_str().unwrap().to_owned()].map(char_p::new);
        let [known, unknown] = ["PNG", ".unknownloomtype"].map(char_p::new);
        for edge in [16, 32, 48, 256] {
            for (is_type, item) in [(false, &text), (false, &own), (true, &known), (true, &unknown)] {
                let ask = if is_type { loom_shell_type_icon } else { loom_shell_file_icon };
                let picture = ask(item.as_ref(), f64::from(edge), 10.);
                let pixels = PIXELS.take();
                assert!(picture.width == picture.height && (picture.width == edge || edge == 256 && picture.width == 48), "{item:?} {picture:?}");
                assert_eq!(pixels.len(), picture.width as usize * picture.height as usize * 4);
                let alpha = || pixels.iter().skip(3).step_by(4);
                assert!(alpha().any(|alpha| *alpha == 255) && alpha().any(|alpha| *alpha == 0), "{item:?} {edge}");
            }
        }
        let missing = char_p::new(folder.path("missing.txt"));
        assert_eq!(loom_shell_file_icon(missing.as_ref(), 48., 48.), LoomShellPicture::default());
        assert_eq!(loom_shell_file_icon(text.as_ref(), 0., 48.), LoomShellPicture::default());
    }

    #[test]
    fn an_icon_without_alpha_is_cut_out() {
        let folder = Folder::new("mask");
        let path = folder.path("old.ico");
        let header = [0, 1, 1, 0x3030, 0, 1, 24, 7336, 0, 22, 0, 40, 0, 48, 0, 96, 0, 1, 24].into_iter().chain([0; 12]).flat_map(u16::to_le_bytes);
        let (colors, mask) = ([[0, 0, 255].repeat(48 * 24), [0; 3].repeat(48 * 24)].concat(), [[0; 8 * 24], [255; 8 * 24]].concat());
        fs::write(&path, header.chain(colors).chain(mask).collect::<Vec<_>>()).unwrap();
        assert_eq!(ends(&drawn(&path, 48)), [0, 0, 0, 0, 255, 0, 0, 255]);
    }

    #[test]
    fn local_file_state_contains_metadata() {
        let folder = Folder::new("state");
        let path = folder.path("файл.txt");
        fs::write(&path, "four").unwrap();
        let found = state(&path).unwrap();
        assert!(found.size == 4 && found.written > 0);
        assert!(state(folder.0.to_str().unwrap()).unwrap().attributes & co::FILE_ATTRIBUTE::DIRECTORY.raw() != 0);
        assert!(state(&folder.path("missing")).is_none());
    }

    #[test]
    fn cached_pictures_win_and_cloud_files_never_extract() {
        let flags = RefCell::new(Vec::new());
        let draw = |_: &str, _: i32, flag| {
            flags.borrow_mut().push(flag);
            (flag == EXTRACT).then(|| Picture { width: 64, ..Default::default() })
        };
        let file = |attributes| Some(FileState { written: 1, size: 2, attributes });
        let location = |_: &str| Some((1, 1, 0));
        for attribute in [0x1000, 0x4_0000, 0x40_0000] {
            assert!(sample_thumbnail("file", 64, |_| file(attribute), location, draw).is_none());
            assert_eq!(flags.take(), [CACHE_ONLY]);
        }
        assert!(sample_thumbnail("file", 64, |_| file(DIRECTORY), location, draw).is_none());
        assert!(flags.take().is_empty());
        assert!(sample_thumbnail("file", 64, |_| file(0), location, draw).is_some());
        assert_eq!(flags.take(), [CACHE_ONLY, EXTRACT]);
        let cached = |_: &str, _: i32, flag| {
            flags.borrow_mut().push(flag);
            Some(Picture { width: 32, ..Default::default() })
        };
        assert!(sample_thumbnail("file", 32, |_| file(0), location, cached).is_some());
        assert_eq!(flags.take(), [CACHE_ONLY]);
        assert!(sample_thumbnail("file", 64, |_| file(0x1000), location, cached).is_some());
        assert_eq!(flags.take(), [CACHE_ONLY]);
        assert!(sample_thumbnail("file", 64, |_| file(0), location, cached).is_some());
        assert_eq!(flags.take(), [CACHE_ONLY, EXTRACT]);
    }

    #[test]
    fn a_replacement_during_cache_or_extraction_is_discarded() {
        use std::cell::Cell;
        let version = Cell::new(0);
        let state = |_: &str| Some(FileState { written: 10, size: 40, attributes: 0 });
        let identity = |_: &str| Some((0, version.get(), 0));
        for replaced_during in [CACHE_ONLY, EXTRACT] {
            let calls = RefCell::new(Vec::new());
            let draw = |_: &str, _: i32, flags| {
                calls.borrow_mut().push(flags);
                if flags == replaced_during { version.set(version.get() + 1); }
                (flags == EXTRACT).then(|| Picture { width: 64, ..Default::default() })
            };
            assert!(sample_thumbnail("file", 64, state, identity, draw).is_none());
            assert_eq!(*calls.borrow(), if replaced_during == CACHE_ONLY { &[CACHE_ONLY][..] } else { &[CACHE_ONLY, EXTRACT][..] });
        }
        for changed in [FileState { written: 11, size: 40, attributes: 0 }, FileState { written: 10, size: 41, attributes: 0 }] {
            let current = Cell::new(state("").unwrap());
            let draw = |_: &str, _: i32, flags| {
                assert_eq!(flags, CACHE_ONLY);
                current.set(changed);
                Some(Picture { width: 64, ..Default::default() })
            };
            assert!(sample_thumbnail("file", 64, |_| Some(current.get()), identity, draw).is_none());
        }
    }

    #[test]
    fn an_in_place_write_between_metadata_and_handle_reads_is_discarded() {
        use std::{cell::Cell, io::Write, time::SystemTime};
        let folder = Folder::new("rewrite");
        let path = folder.path("file.png");
        fs::write(&path, b"old!").unwrap();
        let original = identity(&path).unwrap();
        let reads = Cell::new(0);
        let read = |path: &str| {
            let snapshot = state(path);
            if reads.replace(reads.get() + 1) == 1 {
                let mut file = fs::File::options().write(true).open(path).unwrap();
                file.write_all(b"new!").unwrap();
                file.set_times(fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000))).unwrap();
            }
            snapshot
        };
        let cached = |_: &str, _: i32, flags: i32| (flags == CACHE_ONLY).then(|| Picture { width: 64, ..Default::default() });
        assert!(sample_thumbnail(&path, 64, read, identity, cached).is_none());
        assert_eq!(reads.get(), 2);
        let rewritten = identity(&path).unwrap();
        assert_eq!((original.0, original.1), (rewritten.0, rewritten.1));
        assert_ne!(original.2, rewritten.2);
    }

    #[test]
    fn invalid_file_addresses_and_sizes_are_refused() {
        static ANSWERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        extern "C" fn reply(id: u32, picture: LoomShellPicture, _: f64) {
            ANSWERS.lock().unwrap().push(id + picture.width);
        }
        for (index, address) in ["https://example.test/a.png", "file://example.test/share/a.png", "file://user@localhost/C:/a.png",
            "file://localhost:80/C:/a.png", "file:///C:/folder%2Fa.png", "file:///C:/../a.png", "file:///C:/CON.txt", "file:///C:/bad%7F.png"].into_iter().enumerate()
        {
            assert!(thumbnail_path(address).is_none(), "{address}");
            loom_thumbnail_start(index as u32, char_p::new(address).as_ref(), 32.0, 32.0, 1.0, reply);
        }
        for (width, height, scale) in [(0.0, 32.0, 1.0), (32.0, f64::NAN, 1.0), (32.0, 32.0, f64::INFINITY)] {
            loom_thumbnail_start(8, char_p::new("file:///C:/a.png").as_ref(), width, height, scale, reply);
        }
        assert_eq!(*ANSWERS.lock().unwrap(), [0, 1, 2, 3, 4, 5, 6, 7, 8, 8, 8]);
        assert_eq!(thumbnail_path("file://localhost/C:/a.png").as_deref(), Some(r"C:\a.png"));
        assert_eq!(Target::new(1280.0, 12.0, 2.0).unwrap().pixels, 1024);
        let target = Target::new(10.5, 2.0, 2.0).unwrap();
        assert_eq!(target.pixels, 21);
        assert_eq!(target.fitted(&Picture { width: 42, ..Default::default() }), 4.0);
    }

    pub(super) struct Pause {
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
        _done: mpsc::Sender<()>,
    }

    impl Pause {
        pub(super) fn wait(&self) {
            let _ = self.entered.send(());
            let _ = self.release.recv();
        }
    }

    static PAUSES: Mutex<Vec<(String, Pause)>> = Mutex::new(Vec::new());

    pub(super) fn take_pause(path: &str) -> Option<Pause> {
        let mut pauses = PAUSES.lock().unwrap();
        let index = pauses.iter().position(|(name, _)| name == path)?;
        Some(pauses.swap_remove(index).1)
    }

    const WAIT: Duration = Duration::from_secs(3);
    static QUEUE_TEST: Mutex<()> = Mutex::new(());
    static ANSWERS: Mutex<Option<mpsc::Sender<(u32, u32)>>> = Mutex::new(None);

    extern "C" fn reply(id: u32, picture: LoomShellPicture, _: f64) {
        if let Some(send) = ANSWERS.lock().unwrap().as_ref() {
            let _ = send.send((id, picture.width));
        }
    }

    struct Gate {
        began: mpsc::Receiver<()>,
        resume: mpsc::Sender<()>,
        finished: mpsc::Receiver<()>,
    }

    impl Gate {
        fn new(path: &str) -> Self {
            let (entered, began) = mpsc::channel();
            let (resume, release) = mpsc::channel();
            let (_done, finished) = mpsc::channel();
            PAUSES.lock().unwrap().push((path.to_owned(), Pause { entered, release, _done }));
            Self { began, resume, finished }
        }

        fn started(&self) { self.began.recv_timeout(WAIT).unwrap(); }

        fn finish(self) {
            self.resume.send(()).unwrap();
            assert_eq!(self.finished.recv_timeout(WAIT), Err(mpsc::RecvTimeoutError::Disconnected));
        }
    }

    struct QueueProbe {
        folder: Folder,
        answers: mpsc::Receiver<(u32, u32)>,
        _lock: MutexGuard<'static, ()>,
    }

    impl QueueProbe {
        fn new(name: &str) -> Self {
            let lock = QUEUE_TEST.lock().unwrap_or_else(PoisonError::into_inner);
            let (send, answers) = mpsc::channel();
            *ANSWERS.lock().unwrap() = Some(send);
            Self { folder: Folder::new(name), answers, _lock: lock }
        }

        fn start(&self, id: u32, path: &str) {
            let address = super::super::pasteboard::windows::file_address(path).unwrap();
            loom_thumbnail_start(id, char_p::new(address.as_str()).as_ref(), 64.0, 64.0, 1.0, reply);
        }

        fn gate(&self, id: u32, name: &str) -> Gate {
            let path = self.folder.picture(name, 128, 128);
            let gate = Gate::new(&path);
            self.start(id, &path);
            gate
        }

        fn queued(&self, count: usize) {
            let (queue, _) = CHANGED.wait_timeout_while(queue(), WAIT, |queue| queue.waiting.len() < count).unwrap();
            assert_eq!(queue.waiting.len(), count);
        }

        fn expire(&self, count: usize) {
            let mut queue = queue();
            assert!(queue.pending.len() >= count);
            let now = Instant::now();
            for pending in queue.pending.iter_mut().take(count) {
                pending.until = now;
            }
            CHANGED.notify_all();
        }

        fn answer(&self) -> (u32, u32) { self.answers.recv_timeout(WAIT).unwrap() }

        fn success(&self, expected: u32) {
            let (id, width) = self.answer();
            assert_eq!(id, expected);
            assert!(width > 0);
        }

        fn idle(&self) {
            let (queue, _) = CHANGED.wait_timeout_while(queue(), WAIT, |queue| queue.watching).unwrap();
            assert!(!queue.watching);
            assert_eq!(self.answers.try_recv(), Err(mpsc::TryRecvError::Empty));
        }
    }

    impl Drop for QueueProbe {
        fn drop(&mut self) {
            *ANSWERS.lock().unwrap() = None;
            PAUSES.lock().unwrap().clear();
        }
    }

    #[test]
    fn a_file_replaced_in_the_shell_queue_is_discarded() {
        let probe = QueueProbe::new("queued");
        let first = probe.gate(1, "first.png");
        let second = probe.gate(2, "second.png");
        first.started();
        second.started();
        let name = "pending #%20.png";
        let path = probe.folder.picture(name, 128, 128);
        probe.start(3, &path);
        probe.queued(1);
        fs::rename(&path, probe.folder.path("original.png")).unwrap();
        probe.folder.picture(name, 96, 96);
        first.finish();
        probe.success(1);
        assert_eq!(probe.answer(), (3, 0), "queued request accepted the replacement");
        second.finish();
        probe.success(2);
        probe.idle();
    }

    #[test]
    fn timeouts_reclaim_replies_without_unbounded_shell_workers() {
        let probe = QueueProbe::new("stalled");
        let first = probe.gate(1, "first.png");
        let second = probe.gate(2, "second.png");
        first.started();
        second.started();
        let third = probe.gate(3, "third.png");
        let fourth = probe.gate(4, "fourth.png");
        probe.queued(2);
        probe.expire(2);
        assert_eq!(probe.answer(), (1, 0));
        assert_eq!(probe.answer(), (2, 0));
        third.started();
        fourth.started();

        let path = probe.folder.picture("waiting #%20.png", 128, 128);
        let expired = Gate::new(&path);
        let overflow = 5 + WAITING as u32;
        for id in 5..=overflow {
            probe.start(id, &path);
        }
        assert_eq!(probe.answers.try_recv(), Ok((overflow, 0)));
        probe.queued(WAITING);
        probe.expire(WAITING + 2);
        for id in 3..overflow {
            assert_eq!(probe.answer(), (id, 0));
        }
        let next = probe.gate(overflow + 1, "next.png");
        probe.queued(1);
        assert_eq!(next.began.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert_eq!(expired.began.try_recv(), Err(mpsc::TryRecvError::Empty));

        first.finish();
        next.started();
        second.finish();
        third.finish();
        fourth.finish();
        assert_eq!(expired.began.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert_eq!(probe.answers.try_recv(), Err(mpsc::TryRecvError::Empty));
        next.finish();
        probe.success(overflow + 1);
        probe.idle();
    }

    fn ask(queue: &mut Queue, ids: std::ops::Range<u32>, reply: Reply) {
        for id in ids {
            assert!(queue.accept(id, r"C:\a.png".into(), Target::new(64.0, 64.0, 1.0).unwrap(), reply));
        }
    }

    #[test]
    fn files_that_never_answer_leave_room_for_the_next() {
        let mut queue = Queue::new();
        ask(&mut queue, 0..6, reply);
        let read = |queue: &mut Queue| {
            let mut started = Vec::new();
            assert!(queue.start(|input| { started.push(input.number); true }, |_| panic!()).is_empty());
            started
        };
        let expire = |queue: &mut Queue| {
            let now = Instant::now();
            queue.pending.iter_mut().take(2).for_each(|pending| pending.until = now);
            iter::from_fn(|| queue.expired(now)).map(|pending| pending.id).collect::<Vec<_>>()
        };
        assert_eq!(read(&mut queue), [0, 1]);
        assert!(read(&mut queue).is_empty());
        assert_eq!(expire(&mut queue), [0, 1]);
        assert_eq!(read(&mut queue), [2, 3]);
        assert_eq!(expire(&mut queue), [2, 3]);
        assert!(read(&mut queue).is_empty());
        queue.preparing.end(0);
        assert_eq!(read(&mut queue), [4]);
    }

    #[test]
    fn a_worker_that_cannot_start_answers_each_request_once_after_unlocking() {
        static LOCAL: Mutex<Queue> = Mutex::new(Queue::new());
        static ANSWERED: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());
        extern "C" fn record(id: u32, _: LoomShellPicture, _: f64) {
            ANSWERED.lock().unwrap().push((id, LOCAL.try_lock().is_ok()));
        }
        let mut queue = LOCAL.lock().unwrap();
        ask(&mut queue, 0..3, record);
        assert!(settle(queue, |_| false, |_| panic!()).is_none());

        let mut queue = LOCAL.lock().unwrap();
        ask(&mut queue, 3..6, record);
        let file = FileState { written: 0, size: 0, attributes: 0 };
        while let Some(input) = queue.incoming.pop_front() {
            queue.waiting.push_back(Request { input, snapshot: Snapshot { file, identity: None } });
        }
        assert!(settle(queue, |_| panic!(), |_| false).is_none());

        let queue = settle(LOCAL.lock().unwrap(), |_| panic!(), |_| panic!()).unwrap();
        assert!(queue.pending.is_empty() && queue.preparing.0.is_empty() && queue.running.0.is_empty());
        assert_eq!(*ANSWERED.lock().unwrap(), [0, 1, 2, 3, 4, 5].map(|id| (id, true)));
    }

    #[test]
    fn pixels_are_read_once_and_only_whole() {
        assert_eq!(hold(Some(Picture { width: 1, height: 1, pixels: vec![1, 2, 3, 4] })), LoomShellPicture { width: 1, height: 1 });
        let mut pixels = [0; 4];
        assert!(loom_shell_picture_read(pixels.as_mut_slice().into()) && pixels == [1, 2, 3, 4]);
        assert!(!loom_shell_picture_read(pixels.as_mut_slice().into()));
        hold(Some(Picture { width: 1, height: 1, pixels: vec![1, 2, 3, 4] }));
        assert!(!loom_shell_picture_read([0; 3].as_mut_slice().into()));
    }

    fn traced(calls: &RefCell<Vec<(i32, i32)>>, answer: impl Fn(i32) -> bool) -> impl Fn(&str, i32, i32) -> Option<Picture> {
        move |_, side, flags| {
            calls.borrow_mut().push((side, flags));
            answer(flags).then(|| Picture { width: side as u32, ..Default::default() })
        }
    }

    #[test]
    fn a_thumbnail_is_asked_for_in_pixels_and_shown_in_points() {
        let target = || Target::new(40.0, 30.0, 2.0).unwrap();
        assert_eq!(target().pixels, 80);
        for (width, height, scale) in [(80, 60, 2.0), (160, 120, 4.0), (20, 10, 2.0)] {
            assert_eq!(target().fitted(&Picture { width, height, ..Default::default() }), scale);
        }
        for (width, height, scale, pixels) in [(10.0, 33.0, 1.5, 50), (5000.0, 10.0, 2.0, 1024)] {
            assert_eq!(Target::new(width, height, scale).unwrap().pixels, pixels);
        }
        for (width, height, scale) in [(0.0, 10.0, 2.0), (10.0, -1.0, 2.0), (f64::INFINITY, 10.0, 2.0), (10.0, 10.0, 0.0), (10.0, 10.0, f64::NAN)] {
            assert!(Target::new(width, height, scale).is_none(), "{width} {height} {scale}");
        }
    }

    #[test]
    fn a_cached_picture_of_a_replaced_or_lost_file_is_discarded() {
        use std::cell::Cell;
        let state = |_: &str| Some(FileState { written: 10, size: 40, attributes: 0 });
        for (next, shown) in [(Some((1, 7, 3)), true), (Some((1, 8, 3)), false), (None, false)] {
            let (current, calls) = (Cell::new(Some((1, 7, 3))), RefCell::new(Vec::new()));
            let draw = traced(&calls, |_| { current.set(next); true });
            assert_eq!(sample_thumbnail("file", 80, state, |_| current.get(), draw).is_some(), shown, "{next:?}");
            assert_eq!(calls.take(), [(80, 0x18)]);
        }
    }

    #[test]
    fn a_file_that_takes_the_place_of_an_equal_one_has_another_identity() {
        use std::time::SystemTime;
        let folder = Folder::new("identity");
        let [path, next] = ["a.pdf", "next.pdf"].map(|name| folder.path(name));
        for (path, bytes) in [(&path, [1, 2, 3, 4]), (&next, [8, 7, 6, 5])] {
            fs::write(path, bytes).unwrap();
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
            fs::File::options().write(true).open(path).unwrap().set_times(fs::FileTimes::new().set_modified(time)).unwrap();
        }
        let facts = |path: &str| state(path).map(|file| (file.written, file.size));
        let (seen, first) = (facts(&path), identity(&path));
        assert!(first.is_some());
        assert_eq!((facts(&next), identity(&path)), (seen, first));
        let replaced = |_: &str, _: i32, flags: i32| {
            fs::rename(&next, &path).unwrap();
            (flags == CACHE_ONLY).then(|| Picture { width: 64, ..Default::default() })
        };
        assert!(sample_thumbnail(&path, 64, state, identity, replaced).is_none());
        assert_eq!(facts(&path), seen);
        assert!(identity(&path).is_some_and(|found| Some(found) != first));
    }

    #[test]
    fn a_folder_a_missing_file_and_a_cloud_file_are_never_opened() {
        let opened = |_: &str| -> Option<FileIdentity> { panic!("the file was opened") };
        for file in [None, Some(FileState { written: 1, size: 0, attributes: DIRECTORY })] {
            assert!(Snapshot::capture("file", |_| file, opened).is_none());
        }
        for attribute in [0x1000, 0x4_0000, 0x40_0000] {
            let state = |_: &str| Some(FileState { written: 1, size: 10, attributes: attribute | 0x20 });
            for cached in [false, true] {
                let calls = RefCell::new(Vec::new());
                assert_eq!(sample_thumbnail("file", 80, state, opened, traced(&calls, |_| cached)).is_some(), cached);
                assert_eq!(calls.take(), [(80, 0x18)], "{attribute:#x}");
            }
        }
    }

    #[test]
    fn a_picture_is_made_and_shown_only_while_its_file_stays_the_same() {
        use std::cell::Cell;
        let file = |written, size, attributes| Some(FileState { written, size, attributes });
        let (asked, made) = ((80, 0x18), (80, 0x09));
        for (next, same) in [
            (file(1, 10, 0x80), true), (file(2, 10, 0x20), false), (file(1, 11, 0x20), false), (file(1, 10, DIRECTORY), false), (None, false),
        ] {
            let show = |changes: i32, answers: i32| {
                let (current, calls) = (Cell::new(file(1, 10, 0x20)), RefCell::new(Vec::new()));
                let draw = traced(&calls, |flags| {
                    if flags == changes { current.set(next); }
                    flags == answers
                });
                let shown = sample_thumbnail("file", 80, |_| current.get(), |_| None, draw).is_some();
                (shown, calls.take())
            };
            assert_eq!(show(CACHE_ONLY, CACHE_ONLY), (same, vec![asked]));
            assert_eq!(show(CACHE_ONLY, EXTRACT), (same, if same { vec![asked, made] } else { vec![asked] }));
            assert_eq!(show(EXTRACT, EXTRACT), (same, vec![asked, made]));
        }
        for attribute in [0x1000, 0x4_0000, 0x40_0000] {
            let (current, calls) = (Cell::new(file(1, 10, 0x20)), RefCell::new(Vec::new()));
            let draw = traced(&calls, |flags| { current.set(file(1, 10, attribute)); flags == EXTRACT });
            assert!(sample_thumbnail("file", 80, |_| current.get(), |_| None, draw).is_none());
            assert_eq!(calls.take(), [asked], "{attribute:#x}");
        }
    }

    #[test]
    fn a_request_that_times_out_after_the_cache_is_not_made() {
        use std::cell::Cell;
        let file = FileState { written: 1, size: 10, attributes: 0x20 };
        for during_the_check in [false, true] {
            let (active, reads, calls) = (Cell::new(true), Cell::new(0), RefCell::new(Vec::new()));
            let state = |_: &str| {
                reads.set(reads.get() + 1);
                active.set(!during_the_check);
                Some(file)
            };
            let draw = traced(&calls, |flags| { active.set(during_the_check); flags == EXTRACT });
            let found = find_thumbnail("file", 80, Snapshot { file, identity: None }, || active.get(), state, |_| None, draw);
            assert!(found.is_none());
            assert_eq!((reads.get(), calls.take()), (i32::from(during_the_check), vec![(80, 0x18)]));
        }
    }

    #[test]
    fn a_request_that_times_out_before_its_turn_is_never_read() {
        let mut queue = Queue::new();
        ask(&mut queue, 0..3, reply);
        let now = Instant::now();
        assert!((0..3).all(|number| queue.active(number, now)));
        queue.pending.iter_mut().for_each(|pending| pending.until = now);
        assert!((0..3).all(|number| !queue.active(number, now)));
        let expired: Vec<_> = iter::from_fn(|| queue.expired(now)).map(|pending| pending.id).collect();
        assert_eq!(expired, [0, 1, 2]);
        assert!(queue.start(|_| panic!("an expired file was read"), |_| panic!("an expired picture was made")).is_empty());
    }

    #[test]
    fn a_stream_a_device_and_a_root_have_no_thumbnail() {
        assert_eq!(thumbnail_path("file:///C:/Docs/a%20b.pdf").as_deref(), Some(r"C:\Docs\a b.pdf"));
        for address in ["file://server/share/a.pdf", "file:///C:/Docs/NUL.pdf", "file:///C:/a.pdf%3Astream", "file:///a.pdf", "file:///C:/", "https://example.test/a.pdf"] {
            assert_eq!(thumbnail_path(address), None, "{address}");
        }
        for path in ["relative.pdf", r"C:\", r"\\server\share\preview.tmp", "C:\\temp\\bad\u{7f}.pdf"] {
            assert!(!local_item(path), "{path}");
        }
    }
}
