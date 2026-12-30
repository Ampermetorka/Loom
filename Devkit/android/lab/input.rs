pub use input::Received as LabInput;
type LabDriver = fn() -> (Option<std::time::Duration>, Option<LabInput>);

thread_local! {
    pub static LAB_DRIVER: std::cell::Cell<Option<LabDriver>> = const { std::cell::Cell::new(None) };
    static LAB_NEXT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

fn lab_input() -> Option<LabInput> {
    let driver = LAB_DRIVER.get()?;
    if LAB_NEXT.get().is_some_and(|at| at > std::time::Instant::now()) {
        return None;
    }
    let (wait, event) = driver();
    LAB_NEXT.set(wait.map(|wait| std::time::Instant::now() + wait));
    if wait.is_none() {
        LAB_DRIVER.set(None);
    }
    event
}

fn lab_timeout(window: Option<std::time::Duration>) -> Option<std::time::Duration> {
    let lab = LAB_NEXT.get().map(|at| at.saturating_duration_since(std::time::Instant::now()));
    lab.into_iter().chain(window).min()
}
