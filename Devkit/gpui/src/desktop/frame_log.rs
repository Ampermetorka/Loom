use super::panes;
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Redraw,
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
    why: Vec<Why>,
    measured: usize,
    arranged: usize,
    recorded: usize,
    replayed: usize,
    placed: usize,
}

thread_local! {
    static FRAME: RefCell<Frame> = RefCell::default();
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

pub fn asked(why: Why) {
    note(|frame| if !frame.why.contains(&why) { frame.why.push(why) });
}

pub fn forget() {
    FRAME.take();
}

pub fn staged(items: usize, replayed: usize, placed: usize) {
    note(|frame| {
        frame.recorded += items.saturating_sub(replayed + placed);
        frame.replayed += replayed;
        frame.placed += placed;
    });
}

pub fn shown(time: f64, painted: Option<usize>) {
    laid_out();
    let Frame { why, measured, arranged, recorded, replayed, placed } = FRAME.take();
    if system::is_open() {
        let end = painted.map_or("unchanged".into(), |painted| format!("painted={painted}"));
        system::write(&format!("Loom window={} time={time:.3} why={why:?} measured={measured} arranged={arranged} recorded={recorded} replayed={replayed} placed={placed} {end}", panes::current()));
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
