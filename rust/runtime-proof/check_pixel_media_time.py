import json
from pathlib import Path
import subprocess
import sys
import tempfile

from pixels import page, visible
from replay import prepare


def compare(swift, native, root, source):
    bundle = root / "bundles" / source.stem
    subprocess.run([swift, "prepare", source, bundle], check=True)
    row = dict(page=str(source), recorded=True, bundle=str(bundle))
    folder = root / "projection" / source.stem
    folder.mkdir(parents=True)
    prepare(swift, row, folder, root / "telegram/profile")
    result = page(row, swift, native, 60, root)
    if result["status"] != "equal" or not visible(result):
        raise ValueError(result)


def check_key(swift, native, root):
    source = root / "media.loom"
    source.write_text('''import api
import time
state part = 0.5
state since = nil
on start() { since = time.media() }
VStack(spacing: 4) {
    Slider(part).onChange { part = newValue; api.seek(newValue) }.id("bar").frame(width: 140, height: 24)
    Rect().fill(since == 0.25 ? "#339900" : "#cc3300").frame(width: 60, height: 20)
}.frame(width: 160, height: 60)
''')
    source.with_suffix(".libraries.json").write_text(json.dumps(dict(
        name="api", summary="API", functions=[dict(
            name="api.seek", parameters=["part"], optional=0, kind="action",
            access="public", summary="Seek")])))
    source.with_suffix(".mock.json").write_text(json.dumps(dict(
        width=160, height=60, libraries={"api.seek": 1})))
    source.with_suffix(".test.loom").write_text('''test "a page reads the media time after a key moved a slider" {
    focus("bar")
    key("right")
    expectCall("api.seek", count: 1)
    advance(250)
    handle("start")
}
''')
    compare(swift, native, root, source)


def check_mock(swift, native, root):
    source = root / "mocked.loom"
    source.write_text('''import time
state since = -1
state shown = false
on start() { since = time.media() }
on wait() { after(0.1) { since = time.media() } }
on show() { after(0.1) { shown = true } }
VStack {
    if shown { Rect().fill("#ffcc00").frame(width: 60, height: 20).onAppear { since = time.media() } }
    Rect().fill(since == 0.25 ? "#339900" : since == 0 ? "#0033cc" : "#cc3300").frame(width: 60, height: 20)
}.frame(width: 160, height: 60)
''')
    source.with_suffix(".mock.json").write_text(json.dumps(dict(
        width=160, height=60, scenarios=dict(
            still=dict(libraries={"time.media": 10}),
            steps=dict(libraries={"time.media": dict(sequence=[dict(value=1), dict(value=2)])})))))
    source.with_suffix(".test.loom").write_text('''test "a drawn page answers the media time itself" {
    scenario("still")
    advance(250)
    handle("start")
}

test "a drawn page takes no media times from a list" {
    scenario("steps")
    advance(250)
    handle("start")
}

test "a timer between two frames reads the media time of the first" {
    handle("wait")
    advance(250)
}

test "a view that a timer shows between two frames reads the media time of the second" {
    handle("show")
    advance(250)
}
''')
    compare(swift, native, root, source)


if __name__ == "__main__":
    recorders = [Path(argument).resolve() for argument in sys.argv[1:]]
    for check in (check_key, check_mock):
        with tempfile.TemporaryDirectory() as temp:
            check(*recorders, Path(temp))
