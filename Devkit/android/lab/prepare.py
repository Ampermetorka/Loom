from pathlib import Path
import json
import os
import shutil
import subprocess
import sys
import re
from probe import instrument

lab = Path(__file__).resolve().parent
android = lab.parent
out = Path(sys.argv[1])
app = os.environ.get("LAB_APP") == "1"
work = out / "Devkit" / "android"


def write(file, data):
    file.parent.mkdir(parents=True, exist_ok=True)
    if not file.exists() or file.read_text() != data:
        file.write_text(data)


def replace(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"Expected one {old!r}, got {text.count(old)}")
    return text.replace(old, new)


def link(file, target):
    if not file.is_symlink() or file.readlink() != target:
        file.unlink(missing_ok=True)
        file.symlink_to(target)


def timed_bridge():
    src = android.parents[1] / "rust/bridge"
    dest = work / "bridge"
    for crate in ["motion", "runtime", "tools"]:
        link(work / crate, src.parent / crate)
    link(work.parent / "Tests", src.parents[1] / "Tests")
    (dest / "src").mkdir(parents=True, exist_ok=True)
    link(dest / "tests", src / "tests")
    link(dest / "include", src / "include")
    write(dest / "Cargo.toml", (src / "Cargo.toml").read_text().replace('path = "../', f'path = "{src.parent}/' if app else 'path = "../../../rust/'))
    for path in (src / "src").iterdir():
        generated = dest / "src" / path.name
        if path.name == "lib.rs":
            write(generated, path.read_text() + """
pub static LAB_OPEN: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();
thread_local! {
    pub static LAB_LAYOUT: std::cell::Cell<Option<fn(bool)>> = const { std::cell::Cell::new(None) };
}
""" + ("pub use page::{lab_targets, lab_page_storage};\n" if app else ""))
        elif path.name == "page.rs":
            page = path.read_text()
            start = "                let mut page = Page::prepare_hosted("
            end = "                if let (Ok(page), Some(names)) ="
            page = replace(page, start, '                if let Some(call) = crate::LAB_OPEN.get() { call("page.prepare_hosted"); }\n' + start)
            page = replace(page, end, '                if let Some(call) = crate::LAB_OPEN.get() { call("page.prepare_hosted.end"); }\n' + end)
            write(generated, replace(page, '    live.page\n        .step(events, scrolls, surface, &mut live.metrics)', """
    let timing = crate::LAB_LAYOUT.get();
    if let Some(layout) = timing { layout(true); }
    let step = live.page.step(events, scrolls, surface, &mut live.metrics);
    if let Some(layout) = timing { layout(false); }
    step""") + ((lab / "targets.rs").read_text() if app else ""))
        else:
            link(generated, path)


metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", "aarch64-linux-android"
], cwd=android))
renderer = next(Path(p["manifest_path"]).parent for p in metadata["packages"] if p["name"] == "gpui_renderer_wgpu")
crates = instrument(renderer, out, write, replace)
work.mkdir(parents=True, exist_ok=True)
link(work.parent / "gpui", android.parent / "gpui")
link(work.parent / "media", android.parent / "media")
link(work / "src", android / "src")
link(out / "rust", android.parents[1] / "rust")
write(work / "Cargo.toml", '[workspace]\nmembers = ["host", "platform"]\nresolver = "3"\n')
lock = work / "Cargo.lock"
if not lock.exists() or (android / "Cargo.lock").stat().st_mtime_ns > lock.stat().st_mtime_ns:
    shutil.copyfile(android / "Cargo.lock", lock)
for crate in ["host", "platform"]:
    src = android / crate
    for path in (src / "src").glob("*.rs"):
        text = path.read_text()
        if path.name == "program.rs" and app:
            text = replace(text, '    set("HOME", &files);', """    set("HOME", &files);
    for field in ["ONLINE", "MESSAGES", "TABS", "STORIES", "PHONE"] {
        set(&format!("TG_OFFLINE_SEED_{field}"), Path::new("1"));
    }
    let request = std::fs::read_to_string(files.join("scene"))?;
    let scenes = || request.split(|c: char| c == ',' || c.is_whitespace());
    if scenes().any(|s| s == "history-fling") {
        set("TG_OFFLINE_SEED_STRESS", Path::new("1200"));
        set("TG_OFFLINE_SEED_STRESS_RATE", Path::new("0"));
    } else {
        set("TG_OFFLINE_SEED_CHATS", Path::new(if scenes().any(|s| s == "list-fling") { "500" } else { "250" }));
    }
    let sample = files.join("sample");
    if sample.exists() && !request.ends_with(",cached") { std::fs::remove_dir_all(sample)?; }""")
            text = replace(text, ".and_then(|()| start());", ".and_then(|()| crate::desktop::app_lab::install())\n        .and_then(|()| start());")
            marker = "gpui_renderer_wgpu::lab::mark"
            text = replace(text, '    let folder = crate::resources::unpack(&files)?;', """
    if std::fs::read_to_string(files.join("scene"))?.split(',').next() == Some("app-start") {
        crate::desktop::app_lab::startup::begin();
    }
    gpui_renderer_wgpu::lab::mark("resources.unpack");
    let folder = crate::resources::unpack(&files)?;
    gpui_renderer_wgpu::lab::mark("resources.ready");""")
            text = replace(text, "    let program = unsafe", f'    {marker}("dlopen");\n    let program = unsafe')
            text = replace(text, "    LOADED.store", f'    {marker}("dlopen.end");\n    LOADED.store')
            text = replace(text, "    entry();", f'    {marker}("telegram_android_main");\n    entry();')
        elif app and path.name == "resources.rs":
            text = replace(text, "    if !is_kept {", '    if !is_kept { gpui_renderer_wgpu::lab::mark("app.tar");')
        elif path.name == "program.rs":
            text = replace(text, ".and_then(|()| prepare())\n        .and_then(|()| start())",
                           ".and_then(|()| crate::desktop::run_lab())")
            if os.environ.get("LAB_SWIFT") == "1":
                text = replace(text, 'c"libTelegram.so"', 'c"libLoomLab.so"')
                text = replace(text, 'c"telegram_android_main"', 'c"loom_android_start"')
                text = replace(text, 'fn start()', 'pub(crate) fn start()')
                text = replace(text, 'extern "C" fn()>(entry)', 'extern "C" fn() -> bool>(entry)')
                text = replace(text, '    entry();', '    anyhow::ensure!(entry(), "Swift screen failed");')
        if path.name == "lib.rs" and crate == "platform":
            text += '\npub fn lab_dark() -> bool { activity::loom_android_dark() }\npub fn lab_environment() -> Option<String> { activity::text(jni::jni_str!("labEnvironment")) }\n'
            text += 'pub fn lab_memory() -> Option<String> { activity::text(jni::jni_str!("labMemory")) }\n'
            text += 'pub use pacing::lab_vsync_age;\n'
            text += 'pub use window::lab_renderer;\n'
        if app and path.name == "lib.rs" and crate == "platform":
            text += (lab / "input.rs").read_text()
            for method in ("clock", "cycle"):
                text += f'\npub fn lab_{method}() -> Option<String> {{ activity::text(jni::jni_str!("lab{method.capitalize()}")) }}\n'
        if app and path.name == "activity.rs":
            text = replace(text, '    log::info!("{}", text.to_str());',
                           '    if let Some(name) = text.to_str().strip_prefix("lab.start.") { gpui_renderer_wgpu::lab::mark(name); return; }\n    log::info!("{}", text.to_str());')
        if app and path.name == "fonts.rs":
            key = 'pub fn open(folder: &Path, locale: &str) -> Self {'
            text = replace(text, key, key + ' let _fonts = gpui_renderer_wgpu::lab::span("fonts.open", "fonts.open.end");')
        if app and path.name == "window.rs":
            key = 'let renderer = WgpuRenderer::new_with_options(gpu.clone(), &surface, surface.config(), None, false, prepare)?;'
            text = replace(text, key, 'gpui_renderer_wgpu::lab::mark("renderer.new"); ' + key + ' gpui_renderer_wgpu::lab::mark("renderer.ready");')
        if app and path.name == "platform.rs":
            for label, expression in (("poll", "self.poll(timeout)"), ("task", "run_runnable(task)"), ("update", "window.update(self.is_resumed.get())"),
                                      ("receive", "self.receive(&window)"), ("show_frame", "window.show_frame()")):
                text = replace(text, expression, f'gpui_renderer_wgpu::lab::step("main.{label}", || {expression})')
            key = "let cache = unsafe {"
            text = replace(text, key, 'gpui_renderer_wgpu::lab::mark(if previous.is_some() { "gpu.cache.hit" } else { "gpu.cache.miss" }); ' + key)
            for event in ("InitWindow", "Resume", "Pause"):
                key = f"MainEvent::{event}" + ("" if event == "Pause" else " { .. }") + " => {"
                text = replace(text, key, key + f' gpui_renderer_wgpu::lab::mark("Activity.{event}");')
            text = replace(text, "let all = input::read(activity::app());",
                           "let mut all = input::read(activity::app()); all.extend(crate::lab_input());")
            text = replace(text, "self.pass(self.timeout(has_tasks))", "self.pass(crate::lab_timeout(self.timeout(has_tasks)))")
        if path.name == "window.rs" and crate == "platform":
            text = replace(text, "Ok(Self { inner: Rc::new(inner), display })",
                           "let inner = Rc::new(inner); LAB_WINDOW.replace(Rc::downgrade(&inner)); Ok(Self { inner, display })")
            text += """
thread_local! {
    static LAB_WINDOW: RefCell<std::rc::Weak<WindowInner>> = const { RefCell::new(std::rc::Weak::new()) };
}

pub fn lab_renderer() -> Option<Vec<(&'static str, u64)>> {
    let window = LAB_WINDOW.with_borrow(std::rc::Weak::upgrade)?;
    gpui_renderer_wgpu::lab::memory(&window.state.try_borrow().ok()?.renderer)
}
"""
        if path.name == "pacing.rs" and crate == "platform":
            text = replace(text, "self.shown = Some(refresh);",
                           "AGE.set(self.refresh(now).map(|at| now.saturating_duration_since(at))); self.shown = Some(refresh);")
            text += """
thread_local! {
    static AGE: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}
pub fn lab_vsync_age() -> Option<Duration> { AGE.get() }
"""
        if path.name == "activity.rs":
            text = replace(text, "fn text(name:", "pub(crate) fn text(name:")
        write(work / crate / "src" / path.name, text)
    manifest = (src / "Cargo.toml").read_text()
    manifest = re.sub(r"(?m)^(gpui|gpui_renderer_wgpu) = .+$", lambda m: f'{m[1]} = {{ path = "{crates / m[1]}", default-features = false }}', manifest)
    if crate == "host":
        manifest = replace(manifest, 'rustix = { version = "1", features = ["fs"] }', 'rustix = { version = "1", features = ["fs", "time"] }')
        if app or os.environ.get("LAB_SWIFT") == "1":
            timed_bridge()
            manifest = replace(manifest, 'path = "../../../rust/bridge"', 'path = "../bridge"')
        manifest += f"""
[dependencies.gpui_bench_metrics]
path = "{crates}/bench_metrics"

[dependencies.gpui_renderer_wgpu]
path = "{crates}/gpui_renderer_wgpu"

[dependencies.loom-animation-clock]
path = "../../../rust/animation-clock"

[dependencies.serde_json]
version = "1"

[build-dependencies]
loom-compiler = {{ path = "../../../rust/compiler" }}
"""
        manifest = replace(manifest, 'desktop = []', 'desktop = ["gpui/frame-stages"]\nportable = []')
    if app:
        manifest = manifest.replace('"../../../rust/', f'"{android.parents[1]}/rust/').replace('"../../media"', f'"{android.parent}/media"')
    write(work / crate / "Cargo.toml", manifest)
link(work / "host/link.rs", android / "host/link.rs")
builder = (android / "host/build.rs").read_text()
builder = replace(builder, "fn main() -> io::Result<()> {", "fn shared() -> io::Result<()> {")
write(work / "host/build.rs", builder + (lab / ("app_build.rs" if app else "compile.rs")).read_text())
if app:
    project = android.parents[3]
    window = project / "packages/TelegramHost/Android/window"
    for dst, source in [(out / "window", window), (out / "app", project / "rust/app")]:
        manifest = (source / "Cargo.toml").read_text()
        def dependency(match):
            path = (source / match[1]).resolve()
            if path == project / "rust/app":
                path = out / "app"
            if path == android / "host":
                path = work / "host"
            if path == android.parents[1] / "rust/bridge":
                path = work / "bridge"
            return f'path = "{path}"'
        write(dst / "Cargo.toml", re.sub(r'path = "([^"]+)"', dependency, manifest))
        link(dst / "src", source / "src")
    if not (out / "window/Cargo.lock").exists():
        shutil.copyfile(android / "Cargo.lock", out / "window/Cargo.lock")
