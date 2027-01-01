use super::{LoomWindowPlace, loom_host_place_window, report_file};
use crate::desktop::{page_json::{Json, Parts}, stay};
use gpui::{BackgroundExecutor, Task};
use std::{
    cell::RefCell,
    fs, io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}},
    time::Duration,
};

const DELAY: Duration = Duration::from_millis(300);
const STATES: [&str; 3] = ["normal", "maximized", "fullScreen"];

thread_local! {
    static FILE: RefCell<Option<File>> = const { RefCell::new(None) };
}

struct File {
    output: Arc<Output>,
    latest: Option<LoomWindowPlace>,
    pending: Option<Task<()>>,
}

struct Output {
    path: PathBuf,
    version: AtomicU64,
    report_failure: Mutex<bool>,
}

impl Output {
    fn save(&self, place: LoomWindowPlace, version: u64) {
        let mut report_failure = self.report_failure.lock().unwrap();
        if self.version.load(Ordering::Acquire) == version
            && let Err(error) = write(&self.path, place)
            && *report_failure
        {
            *report_failure = false;
            let _ = writeln!(io::stderr(), "LoomDesktop: cannot keep the place of the window: {error}");
        }
    }
}

fn decode(text: &str) -> Option<LoomWindowPlace> {
    let root = Parts::read(text.strip_prefix('\u{feff}').unwrap_or(text))?;
    let name = root.first("state")?.text()?;
    let state = STATES.iter().position(|state| *state == name)? as u32;
    let frame = root.first("frame")?.items()?;
    let [corner, extent, ..] = frame.as_slice() else { return None };
    let pair = |item: &Json<'_>| {
        let parts = item.items()?;
        let [first, second, ..] = parts.as_slice() else { return None };
        Some([first.double()?, second.double()?])
    };
    let ([x, y], [width, height]) = (pair(corner)?, pair(extent)?);
    Some(LoomWindowPlace {
        state, x: (x + width.min(0.)) as f32, y: (y + height.min(0.)) as f32,
        width: width.abs() as f32, height: height.abs() as f32,
    })
}

fn write(path: &Path, LoomWindowPlace { state, x, y, width, height }: LoomWindowPlace) -> io::Result<()> {
    let [x, y, width, height] = [x, y, width, height].map(f64::from);
    if ![x, y, width, height].into_iter().all(f64::is_finite) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "non-finite window coordinates"));
    }
    let state = STATES.get(state as usize).unwrap_or(&STATES[0]);
    let draft = path.with_extension(format!("{}.draft", std::process::id()));
    fs::write(&draft, format!(r#"{{"frame":[[{x},{y}],[{width},{height}]],"state":"{state}"}}"#))
        .and_then(|()| fs::rename(&draft, path))
        .inspect_err(|_| { let _ = fs::remove_file(draft); })
}

pub(in crate::desktop) fn keep_file(path: PathBuf, report_failure: bool) {
    if let Ok(text) = fs::read_to_string(&path)
        && let Some(place) = decode(&text)
    {
        loom_host_place_window(stay::MAIN, place);
    }
    let output = Arc::new(Output { path, version: AtomicU64::new(0), report_failure: Mutex::new(report_failure) });
    FILE.set(Some(File { output, latest: None, pending: None }));
    report_file(true);
}

pub(super) fn moved(place: LoomWindowPlace, executor: &BackgroundExecutor) {
    FILE.with_borrow_mut(|file| {
        let Some(file) = file else { return };
        file.latest = Some(place);
        let version = file.output.version.fetch_add(1, Ordering::Release) + 1;
        let timer = executor.timer(DELAY);
        let output = Arc::clone(&file.output);
        file.pending = Some(executor.spawn(async move {
            timer.await;
            output.save(place, version);
        }));
    });
}

pub(in crate::desktop) fn finish_file() {
    if let Some(File { output, latest, pending }) = FILE.take() {
        report_file(false);
        let version = output.version.fetch_add(1, Ordering::Release) + 1;
        drop(pending);
        if let Some(place) = latest {
            output.save(place, version);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_file_reads_the_old_swift_rectangle_and_state() {
        let normal = LoomWindowPlace { state: 0, x: 1., y: 2., width: 3., height: 4. };
        let maximized = LoomWindowPlace { state: 1, x: -2., y: -2., width: 3., height: 4. };
        for (text, expected) in [
            (r#"{"frame":[[1,2,3],[3,4,5],[]],"state":"normal","extra":true}"#, Some(normal)),
            (r#"{"frame":[[1,2],[3,4]],"state":"normal","state":"fullScreen"}"#, Some(normal)),
            (r#"{"frame":[[1,2],[-3,-4]],"state":"maximized"}"#, Some(maximized)),
            (r#"{"frame":[[-0.0,0.0],[0,0]],"state":"fullScreen"}"#, Some(LoomWindowPlace { state: 2, ..Default::default() })),
            (r#"{"frame":[[3.5e38,0],[0,0]],"state":"normal"}"#, Some(LoomWindowPlace { x: f32::INFINITY, ..Default::default() })),
            (r#"{"frame":[[1e400,0],[0,0]],"state":"normal"}"#, None),
            (r#"{"frame":[[1,2],[3,4]],"state":"unknown"}"#, None),
            (r#"{"frame":[[1,2],[3,4]]}"#, None),
            (r#"{"frame":[[1],[3,4]],"state":"normal"}"#, None),
            (r#"{"frame":[[true,2],[3,4]],"state":"normal"}"#, None),
            (r#"{"frame":[["1",2],[3,4]],"state":"normal"}"#, None),
            (r#"{"frame":[[1,2],[3,4]],"state":"normal"}[]"#, None),
            ("{", None),
        ] {
            assert_eq!(decode(text), expected, "{text}");
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn place_file_replaces_the_previous_contents_for_every_state() {
        use crate::desktop::test_folder::TestFolder;

        let folder = TestFolder::new();
        folder.write("window.json", "old");
        let path = PathBuf::from(folder.path("window.json"));
        let mut seed = 6232u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (((seed >> 32) % 2_000_001) as i32 - 1_000_000) as f32 / 16.
        };
        for index in 0..512 {
            let place = LoomWindowPlace { state: index % 3, x: next(), y: next(), width: next().abs(), height: next().abs() };
            write(&path, place).unwrap();
            assert_eq!(decode(&fs::read_to_string(&path).unwrap()), Some(place));
        }
        let before = fs::read(&path).unwrap();
        assert!(write(&path, LoomWindowPlace { x: f32::NAN, ..Default::default() }).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!path.with_extension(format!("{}.draft", std::process::id())).exists());
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn place_file_can_write_again_after_the_output_folder_is_created() {
        use crate::desktop::test_folder::TestFolder;

        let folder = TestFolder::new();
        let path = PathBuf::from(folder.path("missing/window.json"));
        let output = Output { path: path.clone(), version: AtomicU64::new(0), report_failure: Mutex::new(true) };
        let place = LoomWindowPlace { state: 0, x: -20., y: 30.5, width: 640., height: 480. };
        output.save(place, 0);
        assert!(!*output.report_failure.lock().unwrap());
        assert!(!path.exists());
        folder.write("missing/anchor", "");
        output.save(place, 0);
        assert_eq!(decode(&fs::read_to_string(path).unwrap()), Some(place));
    }

    #[cfg(all(feature = "capture", any(target_os = "linux", target_os = "windows")))]
    #[test]
    fn place_file_sets_the_main_window_start_from_the_saved_frame() {
        use crate::desktop::{place::STARTS, test_folder::TestFolder};

        let folder = TestFolder::new();
        let name = "window.json";
        let saved = r#"{"frame":[[-20,30.5],[640,480]],"state":"fullScreen"}"#;
        folder.write(name, saved);
        let path = PathBuf::from(folder.path(name));
        keep_file(path.clone(), false);
        let start = STARTS.with_borrow_mut(|starts| starts.remove(&stay::MAIN).and_then(|start| start.place));
        assert_eq!(start, Some(LoomWindowPlace { state: 2, x: -20., y: 30.5, width: 640., height: 480. }));
        finish_file();
        assert_eq!(fs::read_to_string(path).unwrap(), saved);
    }

    #[cfg(all(feature = "capture", any(target_os = "linux", target_os = "windows")))]
    #[test]
    fn place_file_waits_after_the_last_move_and_flushes_on_finish() {
        use crate::desktop::test_folder::TestFolder;
        use gpui::TestAppContext;

        let folder = TestFolder::new();
        folder.write("anchor", "");
        let path = PathBuf::from(folder.path("window.json"));
        let mut cx = TestAppContext::single();
        let at = |x| LoomWindowPlace { x, y: 2., width: 640., height: 480., ..Default::default() };
        let read = || fs::read_to_string(&path).ok().and_then(|text| decode(&text));
        keep_file(path.clone(), false);
        cx.update(|app| moved(at(1.), app.background_executor()));
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(150));
        cx.update(|app| moved(at(2.), app.background_executor()));
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(90));
        cx.update(|app| moved(at(1.), app.background_executor()));
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(read(), None);
        cx.advance_clock(Duration::from_millis(201));
        cx.run_until_parked();
        assert_eq!(read(), Some(at(1.)));

        cx.update(|app| moved(at(3.), app.background_executor()));
        cx.run_until_parked();
        finish_file();
        assert_eq!(read(), Some(at(3.)));
        cx.update(|app| moved(at(4.), app.background_executor()));
        cx.advance_clock(DELAY);
        cx.run_until_parked();
        assert_eq!(read(), Some(at(3.)));
    }
}
