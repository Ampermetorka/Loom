fn main() -> io::Result<()> {
    shared()?;
    println!("cargo:rerun-if-env-changed=LAB_SRC");
    let lab = std::path::PathBuf::from(env::var_os("LAB_SRC").unwrap());
    let desktop = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("shared/desktop");
    let modules = desktop.join("mod.rs");
    let driver = lab.join("app.rs");
    fs::write(
        &modules,
        format!("{}\n#[path = {:?}]\npub(crate) mod app_lab;\n", fs::read_to_string(&modules)?, driver),
    )?;
    let window = desktop.join("window.rs");
    let frame = "(hooks.frame)(w, h, window.scale_factor(), time);";
    let place = "    frame_log::count(frame_log::Work::Placed);";
    let prepare = "    STAGING.set(false);\n    contact::flush();";
    let child = "    RUST_PAGE.with_borrow_mut(|page| page.child(name.to_str(), handle, background, media_only))";
    let offset = "pub fn scroll_sample(generation: u64)";
    patch(
        &window,
        &[
            (child, &format!("    if !media_only {{ super::app_lab::child(name.to_str(), handle); }}\n{child}")),
            (
                offset,
                &format!(
                    "pub(super) fn lab_offset() -> Option<f64> {{ SHOWN.with_borrow(|s| s.as_ref()?.scene.indicator_offset()) }}\n{offset}"
                ),
            ),
            (frame, &format!("{{ let _frame = super::app_lab::swift(w, h); {frame} }}")),
            (place, &format!("    let _record = super::app_lab::placed(handle, x, y, zoom, opacity);\n{place}")),
            (prepare, &format!("    let _stage = super::app_lab::stage();\n{prepare}")),
        ],
    )?;
    patch(
        &desktop.join("stage/part.rs"),
        &[(
            "Draw::Particles(step, by) => step.play(time, *by),",
            "Draw::Particles(step, by) => { crate::desktop::app_lab::particles(); step.play(time, *by) },",
        )],
    )?;
    let counter = "    pub fn count(&mut self, code: usize) {";
    let motion = "pub fn moving(kind: Work) {";
    let swift = "        frame.count(Work::Frame as usize);";
    let shown = "let Frame { why, measured, arranged, recorded, replayed, placed, totals } = FRAME.take();";
    patch(
        &desktop.join("frame_log.rs"),
        &[
            (counter, &format!("{counter}\n        super::app_lab::count(code);")),
            ("fn codes(why:", "pub(super) fn codes(why:"),
            ("note(|frame| if !frame.why.contains", "FRAME.with_borrow_mut(|frame| if !frame.why.contains"),
            (swift, &format!("{swift}\n        super::app_lab::reasons(&frame.why, Some(retry));")),
            (shown, &format!("{shown}\n    super::app_lab::reasons(&why, None);")),
            (motion, &format!("{motion}\n    super::app_lab::count(kind as usize);")),
            ("            frame.count(kind as usize);", ""),
            ("gpui_platform::observe_frames(None);", "gpui_platform::observe_frames(Some(source));"),
        ],
    )
}
