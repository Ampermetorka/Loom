use crate::signal;
use gpui::{PlatformDispatcher, Priority, PriorityQueueSender, RunnableVariant, ThreadPriority, TimerQueue, run_runnable, spawn_background_threads};
use std::{
    sync::Arc,
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

pub struct AndroidDispatcher {
    background: PriorityQueueSender<RunnableVariant>,
    timers: Arc<TimerQueue>,
    main_thread: ThreadId,
}

impl AndroidDispatcher {
    pub fn new() -> Self {
        let (background, timers, _threads) = spawn_background_threads("Worker", "Timer", || {}, run_runnable);
        Self { background, timers, main_thread: thread::current().id() }
    }
}

impl Drop for AndroidDispatcher {
    fn drop(&mut self) {
        self.timers.close();
    }
}

impl PlatformDispatcher for AndroidDispatcher {
    fn is_main_thread(&self) -> bool {
        thread::current().id() == self.main_thread
    }

    fn dispatch(&self, runnable: RunnableVariant, priority: Priority) {
        if let Err(unsent) = self.background.send(priority, runnable) {
            std::mem::forget(unsent);
        }
    }

    fn dispatch_after(&self, duration: Duration, runnable: RunnableVariant) {
        self.timers.schedule_after(duration, runnable);
    }

    fn spawn_dedicated_thread(&self, name: String, _: ThreadPriority, body: Box<dyn FnOnce() + Send>) -> anyhow::Result<()> {
        thread::Builder::new().name(name).spawn(body)?;
        Ok(())
    }

    fn now(&self) -> Instant {
        signal::now()
    }
}
