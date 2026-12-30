pub(super) mod gpui_platform {
    pub enum LabInput {
        Input(gpui::PlatformInput),
        Back,
    }

    pub fn app() -> Host { Host }
    pub struct Host;

    impl Host {
        pub fn internal_data_path(self) -> Option<std::path::PathBuf> {
            std::env::var_os("LAB_RUN").map(std::path::PathBuf::from)
        }
    }

    pub fn lab_environment() -> Option<String> { Some("90".into()) }
    pub fn lab_cycle() -> Option<String> { None }
    pub fn lab_vsync_age() -> Option<std::time::Duration> { None }
}

mod gpu {
    pub enum Part { Encode, Staging, Finish, Poll }
    pub fn start(_: fn(Option<Part>)) {}
    pub fn finish() -> ([u64; 3], Vec<f64>) { ([0; 3], Vec::new()) }
    pub static STEP: std::sync::OnceLock<fn(&str, bool)> = std::sync::OnceLock::new();
}

pub(super) fn host_step<T>(name: &str, run: impl FnOnce() -> T) -> T {
    let Some(step) = gpu::STEP.get() else { return run() };
    step(name, true);
    let value = run();
    step(name, false);
    value
}

pub(super) fn painted() {
    METER.with_borrow_mut(|m| {
        if m.start.is_some() && !m.presented {
            m.presented = true;
            m.backend = Some("headless".into());
            fling::presented();
        }
    })
}
