use super::processes;
use loom_win32_shell::{
    assistive::owned_window,
    preview::{PreviewHost, is_safe_regular_file, preview_handler_clsid, validate_path},
};
use safer_ffi::prelude::*;
use std::sync::{Mutex, MutexGuard, PoisonError};
use winsafe::HWND;

type VisibilityChanged = extern "C" fn(bool);
type ShowReply = extern "C" fn(u32, bool);

static CALLBACK: Mutex<Option<VisibilityChanged>> = Mutex::new(None);
static HOST: Mutex<Option<PreviewHost>> = Mutex::new(None);

fn lock<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn emit_visibility(visible: bool) {
    let callback = *lock(&CALLBACK);
    if let Some(callback) = callback {
        callback(visible);
    }
}

fn dpi(owner: u64) -> u32 {
    owned_window(owner)
        .and_then(|window| processes::find(window.0 as u64))
        .unwrap_or_else(HWND::GetDesktopWindow)
        .GetDpiForWindow()
        .max(96)
}

#[ffi_export]
pub fn loom_file_preview_observe(changed: VisibilityChanged) -> bool {
    *lock(&CALLBACK) = Some(changed);
    true
}

#[ffi_export]
pub fn loom_file_preview_stop() {
    *lock(&CALLBACK) = None;
    let previous = lock(&HOST).take();
    drop(previous);
}

#[ffi_export]
pub fn loom_file_preview_show(
    id: u32,
    owner: u64,
    path: char_p::Ref<'_>,
    title: char_p::Ref<'_>,
    reply: ShowReply,
) {
    let path = path.to_str();
    let can_preview = validate_path(path)
        .is_some_and(|ext| is_safe_regular_file(path) && preview_handler_clsid(&ext).is_some());
    let mut host = lock(&HOST);
    if host.is_none() && can_preview {
        *host = PreviewHost::start(emit_visibility);
    }
    let started = host.as_ref().is_some_and(|host| {
        host.show(path.to_owned(), title.to_string(), owner, dpi(owner), move |shown| reply(id, shown))
    });
    drop(host);
    if !started {
        reply(id, false);
    }
}

#[ffi_export]
pub fn loom_file_preview_hide() {
    if let Some(host) = lock(&HOST).as_ref() {
        host.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::{
            atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
            mpsc,
        },
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    use winsafe::co;

    static REPLY_ID: AtomicU32 = AtomicU32::new(0);
    static REPLY_SHOWN: AtomicBool = AtomicBool::new(false);
    static VISIBILITY_CALLS: AtomicUsize = AtomicUsize::new(0);
    static LAST_VISIBLE: AtomicBool = AtomicBool::new(false);
    static REPLY_TX: Mutex<Option<mpsc::Sender<(u32, bool)>>> = Mutex::new(None);
    static VIS_TX: Mutex<Option<mpsc::Sender<bool>>> = Mutex::new(None);

    extern "C" fn on_reply(id: u32, shown: bool) {
        REPLY_ID.store(id, Ordering::SeqCst);
        REPLY_SHOWN.store(shown, Ordering::SeqCst);
        if let Some(tx) = lock(&REPLY_TX).as_ref() {
            let _ = tx.send((id, shown));
        }
    }

    extern "C" fn on_visibility(visible: bool) {
        VISIBILITY_CALLS.fetch_add(1, Ordering::SeqCst);
        LAST_VISIBLE.store(visible, Ordering::SeqCst);
        if let Some(tx) = lock(&VIS_TX).as_ref() {
            let _ = tx.send(visible);
        }
    }

    #[test]
    fn fast_path_rejects_unsafe_paths_and_unknown_extensions() {
        let _guard = crate::desktop::media::tests::exclusive();
        loom_file_preview_stop();
        assert!(loom_file_preview_observe(on_visibility));
        let title = char_p::Box::try_from("Title".to_owned()).unwrap();
        let (send, replies) = mpsc::channel();
        *lock(&REPLY_TX) = Some(send);
        VISIBILITY_CALLS.store(0, Ordering::SeqCst);
        let unknown = std::env::temp_dir().join(format!("loom-{}.loom_nonexistent_ext_999", std::process::id()));
        fs::write(&unknown, "unknown").unwrap();
        for bad in [
            unknown.to_str().unwrap(),
            r"\\server\share\doc.pdf",
            r"C:\folder\..\doc.pdf",
            r"C:\nonexistent\missing.rtf",
        ] {
            let path = char_p::Box::try_from(bad.to_owned()).unwrap();
            loom_file_preview_show(1, 0, path.as_ref(), title.as_ref(), on_reply);
        }
        fs::remove_file(unknown).unwrap();
        *lock(&REPLY_TX) = None;
        assert_eq!(replies.try_iter().collect::<Vec<_>>(), [(1, false); 4]);
        assert_eq!(VISIBILITY_CALLS.load(Ordering::SeqCst), 0);
        assert!(lock(&HOST).is_none());
        loom_file_preview_stop();
    }

    #[test]
    fn a_minimized_preview_comes_back_for_the_next_file() {
        let _guard = crate::desktop::media::tests::exclusive();
        if preview_handler_clsid(".rtf").is_none() {
            return;
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let name = format!("loom_minimized_preview_{stamp}");
        let file = std::env::temp_dir().join(format!("{name}.rtf"));
        fs::write(&file, br"{\rtf1\ansi Hello again.\par}").unwrap();
        let (reply_tx, reply_rx) = mpsc::channel();
        *lock(&REPLY_TX) = Some(reply_tx);
        loom_file_preview_stop();
        let path = char_p::Box::try_from(file.to_string_lossy().into_owned()).unwrap();
        let title = char_p::Box::try_from(name.clone()).unwrap();
        let show = |id| {
            loom_file_preview_show(id, 0, path.as_ref(), title.as_ref(), on_reply);
            assert_eq!(reply_rx.recv_timeout(Duration::from_secs(10)), Ok((id, true)));
        };

        show(1);
        let window = HWND::FindWindow(None, Some(&name)).unwrap().unwrap();
        window.ShowWindow(co::SW::SHOWMINNOACTIVE);
        assert!(window.IsIconic());
        show(2);
        let minimized = window.IsIconic();

        loom_file_preview_stop();
        *lock(&REPLY_TX) = None;
        let _ = fs::remove_file(&file);
        assert!(!minimized);
    }

    #[test]
    fn ffi_previews_real_rtf_and_hides_cleanly() {
        let _guard = crate::desktop::media::tests::exclusive();
        if preview_handler_clsid(".rtf").is_none() {
            return;
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let file = std::env::temp_dir().join(format!("loom_ffi_preview_{stamp}.rtf"));
        fs::write(&file, br"{\rtf1\ansi Hello FFI preview.\par}").unwrap();

        let (reply_tx, reply_rx) = mpsc::channel();
        let (vis_tx, vis_rx) = mpsc::channel();
        *lock(&REPLY_TX) = Some(reply_tx);
        *lock(&VIS_TX) = Some(vis_tx);
        VISIBILITY_CALLS.store(0, Ordering::SeqCst);
        LAST_VISIBLE.store(false, Ordering::SeqCst);

        loom_file_preview_stop();
        assert!(loom_file_preview_observe(on_visibility));

        let path = char_p::Box::try_from(file.to_string_lossy().into_owned()).unwrap();
        let title = char_p::Box::try_from("FFI Preview".to_owned()).unwrap();
        loom_file_preview_show(42, 0, path.as_ref(), title.as_ref(), on_reply);
        assert_eq!(reply_rx.recv_timeout(Duration::from_secs(10)), Ok((42, true)));
        assert_eq!(vis_rx.recv_timeout(Duration::from_secs(5)), Ok(true));
        assert_eq!(REPLY_ID.load(Ordering::SeqCst), 42);
        assert!(REPLY_SHOWN.load(Ordering::SeqCst));
        assert!(LAST_VISIBLE.load(Ordering::SeqCst));

        loom_file_preview_hide();
        assert_eq!(vis_rx.recv_timeout(Duration::from_secs(5)), Ok(false));
        assert!(!LAST_VISIBLE.load(Ordering::SeqCst));
        assert_eq!(VISIBILITY_CALLS.load(Ordering::SeqCst), 2);

        loom_file_preview_stop();
        *lock(&REPLY_TX) = None;
        *lock(&VIS_TX) = None;
        let _ = fs::remove_file(&file);
    }
}
