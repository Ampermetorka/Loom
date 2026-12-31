use std::{
    sync::mpsc::{Sender, channel},
    thread::{Builder, JoinHandle},
};
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

pub struct Awake {
    until: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Awake {
    pub fn start() -> Option<Self> {
        let (until, end) = channel::<()>();
        let (answer, accepted) = channel();
        let hold = move || {
            let needs = ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED;
            let is_held = unsafe { SetThreadExecutionState(needs) }.0 != 0;
            _ = answer.send(is_held);
            if is_held {
                _ = end.recv();
                unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            }
        };
        let thread = Builder::new().name("display-awake".into()).spawn(hold).ok()?;
        accepted.recv().ok()?.then_some(Self { until: Some(until), thread: Some(thread) })
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.until.take();
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}
