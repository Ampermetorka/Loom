fn run_phone_lab(width: f32, height: f32) -> anyhow::Result<()> {
    use gpui::{AppContext, RequestFrameOptions};
    use super::app_lab::{self, gpui_platform::LabInput};
    let mut cx = capture_context();
    let handle: gpui::AnyWindowHandle = cx.open_headless_window(size(px(width), px(height)), screen)?.into();
    cx.platform().window(handle).unwrap().simulate_scale_factor_change(2.);
    cx.update_window(handle, |_, win, _| win.activate_window())?;
    cx.run_until_parked();
    cx.update_window(handle, |_, win, _| {
        note_presence(win);
        tell_presence();
    })?;
    app_lab::install()?;
    let start = std::time::Instant::now();
    let mut last = start;
    let mut next = start;
    let refresh = Duration::from_secs_f64(1. / 90.);
    while start.elapsed() < Duration::from_secs(59) {
        let tick = std::time::Instant::now();
        TICK_TIME.set(Some(100. + tick.duration_since(start).as_secs_f64()));
        app_lab::host_step("main.task", || for _ in 0..6 { attend(); });
        cx.advance_clock(tick.duration_since(last));
        last = tick;
        if tick >= next {
            let (after, event) = app_lab::tick();
            let Some(wait) = after else { return Ok(()) };
            next = tick + wait;
            if let Some(LabInput::Input(mut event)) = event {
                if let gpui::PlatformInput::Touch(ref mut touch) = event {
                    if touch.phase == gpui::TouchPhase::Ended { frame_log::lift(); }
                    contact::flight::observe(touch);
                }
                app_lab::host_step("main.receive", || cx.update_window(handle, |_, win, cx| {
                    win.dispatch_event(event, cx);
                }))?;
            }
        }
        cx.update_window(handle, |_, window, cx| {
            if media::has_completions() && surface::request_redraw() {
                frame_log::asked(Why::Picture);
                request_frame(window, cx);
            }
            if asks() { settle(window, cx); }
        })?;
        cx.platform().window(handle).unwrap().simulate_frame_request(RequestFrameOptions::default());
        cx.run_until_parked();
        let wait = refresh.saturating_sub(tick.elapsed());
        if !wait.is_zero() {
            app_lab::host_step("main.poll", || std::thread::sleep(wait));
        }
    }
    anyhow::bail!("host did not finish within one minute")
}
