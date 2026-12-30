use super::panes;
use std::cell::{Cell, RefCell};

pub(super) const SOURCES: usize = 320;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(usize)]
pub enum Why {
    Redraw = 10,
    Wake,
    Pace,
    Link,
    Turn,
    Scroll,
    Cursor,
    Picture,
    Text,
    Window,
}

#[derive(Default)]
pub struct Frame {
    totals: Option<Box<[u32; SOURCES]>>,
    interval: u64,
    after_motion: bool,
    why: Vec<Why>,
    measured: usize,
    arranged: usize,
    recorded: usize,
    replayed: usize,
    placed: usize,
}

thread_local! {
    static FRAME: RefCell<Frame> = RefCell::default();
    static LIFT: Cell<Option<(u32, f64)>> = const { Cell::new(None) };
}

pub fn lift() {
    LIFT.set(system::is_open().then(|| {
        let window = panes::current();
        let time = super::window::now();
        system::write(&format!("Loom w={window} why=Lift"));
        (window, time)
    }));
}

pub fn motion(moved: impl FnOnce() -> bool) {
    let Some((window, start)) = LIFT.get() else { return };
    if window != panes::current() || !moved() { return; }
    LIFT.set(None);
    if system::is_open() {
        let time = super::window::now();
        let elapsed = ((time - start) * 1000.).clamp(0., 999_999.999);
        system::write(&format!("Loom w={window} why=FirstMovingFrame lift_ms={elapsed:.3}"));
    }
}

fn note(change: impl FnOnce(&mut Frame)) {
    if system::is_open() {
        FRAME.with_borrow_mut(change);
    }
}

fn laid_out() {
    #[cfg(feature = "desktop")]
    {
        let (measured, arranged) = loom_render::take_layout_work();
        note(|frame| {
            frame.measured += measured;
            frame.arranged += arranged;
        });
    }
}

pub fn swap(kept: &mut Frame) {
    laid_out();
    FRAME.with_borrow_mut(|frame| std::mem::swap(frame, kept));
}

#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Work {
    Presented = 1,
    Frame,
    Staged,
    Placed,
    Refill,
    Queued,
    Advanced,
    Missed,
    Glide,
    Wake = 20,
    Pace,
    Link,
    Redraw,
    Window,
    Picture,
    Signal,
    Access,
    Motion,
    Cycle,
    Scene = 83,
    Retained = 86,
    Momentum,
    Gathered,
    Replaced,
    Idle = 98,
    DuringFrame = 111,
    Suppressed,
}

impl Frame {
    pub fn count(&mut self, code: usize) {
        if let Some(tally) = self.totals.as_mut().and_then(|totals| totals.get_mut(code)) {
            *tally = tally.saturating_add(1);
        }
    }
}

pub fn count(work: Work) {
    FRAME.with_borrow_mut(|frame| frame.count(work as usize));
}

pub fn source(reason: u32) {
    if (30..SOURCES as u32).contains(&reason) {
        FRAME.with_borrow_mut(|frame| frame.count(reason as usize));
    }
}

fn enabled() -> bool {
    #[cfg(not(test))]
    let enabled = {
        static COUNTS: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("LOOM_GPUI_FRAME_COUNTS").is_some_and(|v| v == "1"));
        *COUNTS || cfg!(target_os = "android") && system::is_open()
    };
    #[cfg(test)]
    let enabled = system::is_open();
    enabled
}

pub fn sample_after_motion(window: &mut gpui::Window, cx: &gpui::App) {
    if FRAME.with_borrow_mut(|frame| std::mem::take(&mut frame.after_motion)) { sample_idle(window, cx); }
}

pub fn sample_idle(window: &mut gpui::Window, cx: &gpui::App) {
    use std::time::Duration;
    if !enabled() { return; }
    let interval = FRAME.with_borrow(|frame| frame.interval);
    window.spawn(cx, async move |cx| {
        cx.background_executor().timer(Duration::from_secs(3)).await;
        if cx.update(|window, _| {
            panes::enter(window);
            if FRAME.with_borrow(|f| f.interval != interval || f.totals.is_some()) { return false; }
            moving(Work::Idle);
            true
        }).ok() != Some(true) { return; }
        cx.background_executor().timer(Duration::from_secs(6)).await;
        let _ = cx.update(|window, _| {
            panes::enter(window);
            if FRAME.with_borrow(|f| f.interval == interval && f.totals.as_ref().is_some_and(|t| t[Work::Idle as usize] != 0)) {
                rested();
            }
        });
    }).detach();
}

pub fn moving(kind: Work) {
    if enabled() {
        #[cfg(target_os = "android")]
        gpui_platform::observe_frames(Some(source));
        FRAME.with_borrow_mut(|frame| {
            if !matches!(kind, Work::Idle) { frame.interval = frame.interval.wrapping_add(1); }
            frame.totals = Some(Box::new([0; SOURCES]));
            frame.count(kind as usize);
        });
    }
}

pub fn rested() {
    if let Some(totals) = FRAME.with_borrow_mut(|frame| {
        let totals = frame.totals.take()?;
        frame.after_motion = totals[Work::Retained as usize] + totals[Work::Momentum as usize] != 0;
        Some(totals)
    }) {
        #[cfg(target_os = "android")]
        gpui_platform::observe_frames(None);
        let pairs: Vec<_> = totals.iter().enumerate().filter(|(_, count)| **count > 0).collect();
        eprintln!("{pairs:?}");
    }
}

#[cfg(test)]
pub fn total(work: Work) -> u32 {
    FRAME.with_borrow(|frame| frame.totals.as_ref().unwrap()[work as usize])
}

pub fn asked(why: Why) {
    FRAME.with_borrow_mut(|frame| frame.count(why as usize));
    note(|frame| if !frame.why.contains(&why) { frame.why.push(why) });
}

pub fn forget() {
    rested();
    FRAME.take();
}

pub fn staged(items: usize, replayed: usize, placed: usize) {
    count(Work::Scene);
    note(|frame| {
        frame.recorded += items.saturating_sub(replayed + placed);
        frame.replayed += replayed;
        frame.placed += placed;
    });
}

fn codes(why: &[Why]) -> String {
    why.iter().map(|w| match w {
        Why::Redraw => 'R', Why::Wake => 'W', Why::Pace => 'P', Why::Link => 'L',
        Why::Turn => 'T', Why::Scroll => 'S', Why::Cursor => 'C', Why::Picture => 'I',
        Why::Text => 'X', Why::Window => 'N',
    }).collect()
}

pub fn swift(retry: bool) {
    FRAME.with_borrow_mut(|frame| {
        frame.count(Work::Frame as usize);
        if system::is_open() {
            system::write(&format!("Loom w={} why=Swift q={} retry={}", panes::current(), codes(&frame.why), u8::from(retry)));
        }
    });
}

pub fn shown(painted: Option<usize>) {
    laid_out();
    let Frame { why, measured, arranged, recorded, replayed, placed, .. } = FRAME.with_borrow_mut(|frame| {
        if painted.is_some() { frame.count(Work::Presented as usize); }
        let current = Frame {
            totals: frame.totals.take(),
            interval: frame.interval,
            after_motion: frame.after_motion,
            ..Frame::default()
        };
        std::mem::replace(frame, current)
    });
    if system::is_open() {
        let count = |n: usize| n.min(999_999);
        let [m, a, r, e, p] = [measured, arranged, recorded, replayed, placed].map(count);
        let d = painted.map_or(-1, |n| count(n) as i32);
        system::write(&format!("Loom w={} why=[{}] m={m} a={a} r={r} e={e} p={p} d={d}", panes::current(), codes(&why)));
    }
}

#[cfg(all(target_os = "android", not(test)))]
mod system {
    use gpui_platform::trace::{Section, is_trace_enabled};

    pub fn is_open() -> bool {
        is_trace_enabled()
    }

    pub fn write(line: &str) {
        drop(Section::new(line));
    }
}

#[cfg(not(any(target_os = "android", test)))]
mod system {
    use std::sync::LazyLock;

    static WRITES: LazyLock<bool> = LazyLock::new(|| std::env::var_os("LOOM_GPUI_FRAME_LOG").is_some_and(|value| value == "1"));

    pub fn is_open() -> bool {
        *WRITES
    }

    pub fn write(line: &str) {
        eprintln!("{line}");
    }
}

#[cfg(test)]
pub mod system {
    use std::cell::{Cell, RefCell};

    thread_local! {
        static WRITES: Cell<bool> = const { Cell::new(false) };
        static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    pub fn open(writes: bool) {
        WRITES.set(writes);
        loom_render::take_layout_work();
        LINES.take();
    }

    pub fn is_open() -> bool {
        WRITES.get()
    }

    pub fn write(line: &str) {
        LINES.with_borrow_mut(|lines| lines.push(line.split_once(" why=").unwrap().1.into()));
    }

    pub fn lines() -> Vec<String> {
        LINES.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_reasons_and_large_frames_fit_the_marker() {
        system::open(true);
        moving(Work::Motion);
        for reason in [Why::Redraw, Why::Wake, Why::Pace, Why::Link, Why::Turn, Why::Scroll, Why::Cursor, Why::Picture, Why::Text, Why::Window] {
            asked(reason);
        }
        note(|frame| {
            frame.measured = usize::MAX / 2;
            frame.arranged = usize::MAX / 2;
        });
        staged(usize::MAX / 2, 1000000, 2000000);
        swift(true);
        shown(Some(usize::MAX));
        assert_eq!(total(Work::Frame), 1);
        assert_eq!(total(Work::Presented), 1);
        let lines = system::lines();
        assert_eq!(lines[0], "Swift q=RWPLTSCIXN retry=1");
        assert!(lines[1].starts_with("[RWPLTSCIXN] m=999999"));
        assert!(lines.iter().all(|line| line.len() + "Loom w=4294967295 why=".len() < 100));
        system::open(false);
        swift(false);
        assert!(system::lines().is_empty());
        assert_eq!(total(Work::Frame), 2);
        rested();
    }

    #[test]
    fn a_lift_marks_only_the_first_frame_that_moved() {
        system::open(false);
        lift();
        motion(|| panic!());
        assert!(system::lines().is_empty());
        system::open(true);
        lift();
        motion(|| false);
        assert_eq!(system::lines(), ["Lift"]);
        motion(|| true);
        motion(|| panic!());
        let lines = system::lines();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("FirstMovingFrame lift_ms="));
        system::open(false);
    }
}
