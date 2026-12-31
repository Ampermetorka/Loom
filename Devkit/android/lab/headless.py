import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from probe import measure_page

lab = Path(__file__).resolve().parent
host = Path(sys.argv[1]).resolve()
work = Path(os.environ["LANE_DIR"]).resolve()
if not host.is_relative_to(work) or not (host / "packages/Loom").is_dir() or (host / ".git").exists():
    raise SystemExit("Use a disposable host copy under LANE_DIR")
loom = host / "packages/Loom"
gpui = loom / "Devkit/gpui"
desktop = gpui / "src/desktop"
engine_folders = ["rust", "Sources/LoomUI/Shaders"]
bridge = loom / "rust/bridge/src"
output = work / "phone-headless"
output.mkdir(exist_ok=True)


def put(path, text):
    if not path.exists() or path.read_text() != text:
        path.write_text(text)


def commit(revision):
    return subprocess.check_output(["git", "-C", lab.parents[2], "rev-parse", "--verify",
                                    "--end-of-options", revision+"^{commit}"], text=True).strip()


def sync_revision(revision, delta_base):
    local = lab.parents[2]
    rev = commit(revision)
    engine = commit((host / "loom-revision").read_text().strip()) if delta_base else rev
    with tempfile.TemporaryDirectory(dir=work) as staging:
        archive = Path(staging) / "loom.tar"
        for source, paths in [(engine, engine_folders), (rev, ["Devkit/gpui", "Devkit/media"])]:
            subprocess.run(["git", "-C", local, "archive", source, "--output", archive, *paths], check=True)
            subprocess.run(["tar", "xf", archive, "-C", staging], check=True)
        if delta_base:
            patch = subprocess.check_output(["git", "-C", local, "diff", "--binary", commit(delta_base), rev, "--", *engine_folders])
            if patch:
                subprocess.run(["git", "apply", "-"], input=patch, check=True, cwd=staging)
        for folder in (*engine_folders, "Devkit/gpui", "Devkit/media"):
            subprocess.run(["rsync", "-rc", "--delete", "--exclude=target", "--exclude=.build",
                            str(Path(staging) / folder)+"/", str(loom / folder)+"/"], check=True)
    for file in output.glob("source-*"):
        file.unlink()
    put(output / "revision", rev)


if len(sys.argv) > 2:
    sync_revision(sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else "")


def original(path):
    saved = output / f"source-{path.name}"
    if not saved.exists():
        shutil.copyfile(path, saved)
    return saved.read_text()


files = ("mod.rs", "stage.rs", "window.rs", "frame_log.rs")
copy = output / "shared/desktop"
copy.mkdir(parents=True, exist_ok=True)
for name in files:
    (copy / name).write_text(original(desktop / name))
source = (lab.parent / "host/build.rs").read_text()
patch = source[source.index("fn patch("):source.index("fn copy(")]
put(output / "patch.rs", "use std::{env,fs,io,path::Path};\n" + patch + (lab / "app_build.rs").read_text().replace("    shared()?;", ""))
subprocess.run(["rustc", "--edition", "2024", output / "patch.rs", "-o", output / "patch"], check=True)
subprocess.run([output / "patch"], env=dict(os.environ, OUT_DIR=str(output), LAB_SRC=str(output)), check=True)
for name in files:
    text = (copy / name).read_text()
    if name == "window.rs":
        key = "    HOOKS.set(Some(Hooks { frame, input: Some(Input { mouse, scroll, key }) }));"
        if key not in text or text.index(key) < text.index("pub fn loom_host_run("):
            raise ValueError("Missing headless host hook")
        text = text.replace(key, key + '''
    if std::env::var_os("LAB_RUN").is_some() {
        match run_phone_lab(width, height) {
            Ok(()) => std::process::exit(0),
            Err(error) => { eprintln!("{error}"); std::process::exit(2); }
        }
    }''', 1)
        text += (lab / "app_headless.rs").read_text()
    if name == "frame_log.rs":
        text = text.replace("if painted.is_some() { frame.count(", "if painted.is_some() { super::app_lab::painted(); frame.count(")
    put(desktop / name, text)
for name in ["strokes.rs", "fling.rs", "rows.rs"]:
    put(output / name, (lab / name).read_text())
s = (lab / "app.rs").read_text()
s = s.replace('include!("meter.rs");', 'include!("meter.rs");\n' + (lab / "headless_bindings.rs").read_text())
s = s.replace('#[path = "startup.rs"]\npub(crate) mod startup;', "")
s = s.replace("fn tick() -> (Option<Duration>", "pub(super) fn tick() -> (Option<Duration>")
s = s[:s.index('        let phase = if self.result')] + s[s.index('        let scenes = &mut self.result'):]
s = s[:s.index('        if name == "app-start" && phase == 0')] + '''        scenes[name].as_array_mut().unwrap().push(stats);
        self.queue.pop_front();
''' + s[s.index('        self.ready_by = Instant::now() + Duration::from_secs(4);'):]
s = s[:s.index('            if name == "app-start" && !startup')] + s[s.index('            self.initial = Targets::read();'):]
s = s[:s.index('    if input == "app-start" {')] + s[s.index('    anyhow::ensure!(queue.len() == 1'):]
s = s.replace('if name == "app-start" && matches!(phase, TouchPhase::Started) { startup::gesture(); }', "")
s = s[:s.index("    gpui::observe_frame_stages")] + "    gpui::observe_frame_stages(Some(observe));\n    Ok(())\n}\n"
s = s.replace('option_env!("LAB_VARIANT").unwrap_or("app")', '"headless"')
put(output / "app.rs", s)
s = (lab / "meter.rs").read_text()
s = s.replace("use gpui_bench_metrics::{CountingAllocator, allocation_stats};", "").replace("use gpui_renderer_wgpu::lab as gpu;", "")
s = s[:s.index("#[global_allocator]")] + s[s.index("pub const LAYOUT"):]
s = s[:s.index('#[path = "mappings.rs"]')] + '''fn allocations() -> u64 { 0 }
fn memory() -> Value { json!({}) }

''' + s[s.index("impl Meter {"):]
s = s.replace('"draws": draws, "passes": passes, "uploads_bytes": uploads, "allocations": allocated', '"draws": null, "passes": null, "uploads_bytes": null, "allocations": null')
put(output / "meter.rs", s)
put(bridge / "lib.rs", original(bridge / "lib.rs") + '''
thread_local! {
    pub static LAB_LAYOUT: std::cell::Cell<Option<fn(bool)>> = const { std::cell::Cell::new(None) };
}
pub use page::{lab_targets, lab_page_storage};
''')
s = original(bridge / "page.rs")
put(bridge / "page.rs", measure_page(s) + (lab / "targets.rs").read_text())
manifest = gpui / "Cargo.toml"
s = original(manifest).replace('"gpui/test-support",', '"gpui/test-support", "gpui/frame-stages",')
s = s.replace('features = ["event", "fs"]', 'features = ["event", "fs", "time"]').replace("[dependencies]\n", '[dependencies]\nanyhow = "1"\nserde_json = "1"\n')
mac = """[target.'cfg(target_os = "macos")'.dependencies]"""
put(manifest, s + mac + '\nrustix = { version = "1", features = ["time"], optional = true }\nlog = { version = "0.4", optional = true }\n')
