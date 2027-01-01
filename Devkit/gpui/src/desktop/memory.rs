use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{Mode, OFlags, open},
    io::{Errno, write},
};
use safer_ffi::prelude::*;
use std::{
    fs,
    io::{Read as _, Write as _},
    os::{fd::OwnedFd, unix::net::UnixStream},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

mod pressure;
use pressure::{Groups, Level, Pressure};

const STALL: &[u8] = b"some 500000 10000000\0";
const PAUSE: Duration = Duration::from_secs(10);

type Told = extern "C" fn(u32);

static OBSERVED: Mutex<Option<(Told, UnixStream)>> = Mutex::new(None);

fn observed() -> MutexGuard<'static, Option<(Told, UnixStream)>> {
    OBSERVED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn trigger(path: &str) -> Option<OwnedFd> {
    let file = open(path, OFlags::RDWR | OFlags::NONBLOCK | OFlags::CLOEXEC, Mode::empty()).ok()?;
    (write(&file, STALL) == Ok(STALL.len())).then_some(file)
}

fn stalls() -> Option<OwnedFd> {
    trigger("/proc/pressure/memory").or_else(|| {
        let groups = fs::read_to_string("/proc/self/cgroup").ok()?;
        trigger(&format!("/sys/fs/cgroup{}/memory.pressure", Groups::of(&groups).unified?))
    })
}

fn is_due(calls: &mut UnixStream, trigger: &mut Option<OwnedFd>, due: &mut Option<Instant>) -> bool {
    loop {
        let limit = due.map(|due| due.saturating_duration_since(Instant::now()));
        if limit == Some(Duration::ZERO) {
            *due = None;
            return true;
        }
        let limit = limit.and_then(|limit| Timespec::try_from(limit).ok());
        let mut sources = vec![PollFd::new(&*calls, PollFlags::IN)];
        sources.extend(trigger.iter().map(|trigger| PollFd::new(trigger, PollFlags::PRI)));
        match poll(&mut sources, limit.as_ref()) {
            Ok(0) | Err(Errno::INTR) => continue,
            Ok(_) => {}
            Err(_) => return false,
        }
        let (called, stalled) = (sources[0].revents(), sources.get(1).map_or(PollFlags::empty(), PollFd::revents));
        if !called.is_empty() {
            return calls.read(&mut [0; 16]).is_ok_and(|count| count > 0);
        }
        if stalled.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL) {
            *trigger = None;
        } else if stalled.contains(PollFlags::PRI) {
            return true;
        }
    }
}

struct Watch {
    pressure: Pressure,
    is_blind: bool,
    pause: Duration,
    due: Option<Instant>,
}

impl Watch {
    fn new(is_blind: bool, pause: Duration) -> Self {
        Self { pressure: Pressure::default(), is_blind, pause, due: None }
    }

    fn read(&mut self, read: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Level> {
        let level = self.pressure.read(&read);
        if self.is_blind || level.is_some_and(|level| level > Level::Calm) {
            self.due.get_or_insert_with(|| Instant::now() + self.pause);
        } else {
            self.due = None;
        }
        level
    }

    fn follow(mut self, mut calls: UnixStream, mut trigger: Option<OwnedFd>, read: impl Fn(&str) -> Option<Vec<u8>>, told: impl Fn(Level)) {
        loop {
            if let Some(level) = self.read(&read) {
                told(level);
            }
            if !is_due(&mut calls, &mut trigger, &mut self.due) {
                return;
            }
        }
    }
}

fn warning(value: u8) -> Option<Level> {
    match value {
        0..50 => None,
        u8::MAX => Some(Level::Critical),
        _ => Some(Level::Warning),
    }
}

pub fn warned(value: u8) {
    let told = observed().as_ref().map(|(told, _)| *told);
    if let Some((told, level)) = told.zip(warning(value)) {
        told(level as u32);
        told(Level::Calm as u32);
    }
}

#[ffi_export]
pub fn loom_memory_observe(told: extern "C" fn(u32)) {
    let mut observed = observed();
    if observed.as_mut().is_some_and(|(_, calls)| calls.write_all(&[0]).is_ok()) {
        return;
    }
    let Ok((calls, heard)) = UnixStream::pair() else {
        return;
    };
    let work = move || {
        let trigger = stalls();
        Watch::new(trigger.is_none(), PAUSE).follow(heard, trigger, |path| fs::read(path).ok(), |level| told(level as u32));
    };
    if thread::Builder::new().name("loom-memory".into()).spawn(work).is_ok() {
        *observed = Some((told, calls));
    }
}

#[ffi_export]
pub fn loom_memory_stop() {
    observed().take();
}

#[cfg(test)]
mod tests;
