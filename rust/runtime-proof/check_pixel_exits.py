import json
from pathlib import Path
import subprocess
import sys
import tempfile

from pixels import page
from replay import prepare


def check(swift, native):
    replay_exit(swift, native, "explicit exit", group("", '.transition("fade/0.2/linear|fade/0.2/linear")'))
    replay_exit(swift, native, "timed exit", group("meta structuralAnimation = 0.2", ""))
    replay_exit(swift, native, "resize before the parent first appears", '''state phase = 0
on show() { withAnimation(0.25) { phase += 1 } }
on hide() { withAnimation(0.25) { phase = 3 } }

ZStack {
    Rect().fill("#242424").frame(width: 120, height: 60)
    if phase > 0 {
        ZStack {
            if phase > 1 {
                Rect().fill("#cc6633").frame(width: phase == 2 ? 10 : 30, height: 20)
            }
        }.frame(width: 80, height: 50).transition(.fade)
    }
}
''', [{"handle": {"name": "show", "args": []}}] * 2)
    replay_exit(swift, native, "first push", '''state visible = true
state direction = ""
on hide() {
    direction = "pushFromLeft"
    visible = false
}

ZStack {
    Rect().fill("#242424").frame(width: 120, height: 60)
    ZStack {
        if visible {
            Rect().fill("#cc6633").frame(width: 50, height: 24)
        } else {
            Rect().fill("#003399").frame(width: 20, height: 10)
        }
    }.frame(width: 90, height: 40).contentTransition(direction).clip()
}.frame(width: 160, height: 80)
''')
    replay_exit(swift, native, "clipped gradient swap", '''state visible = true
on hide() { visible = false }

ZStack(alignment: .topLeading) {
    ZStack(alignment: .topLeading) {
        if visible {
            ZStack(alignment: .topLeading) {
                Rect().fill("#ffffff").frame(width: 160, height: 80)
                Rect().frame(width: 160, height: 24).gradient(colors: ["#ffffff00", "#ffffffff"], angle: 90).offset(y: 56)
            }.frame(width: 160, height: 80)
        } else {
            Rect().fill("#0000ff").frame(width: 160, height: 80)
        }
    }.frame(width: 160, height: 80).contentTransition("fade").clip()
    Rect().fill("#111111").frame(width: 8, height: 8)
}.frame(width: 160, height: 80)
''')


def group(header, transition):
    return header + '''
state visible = true
on hide() { visible = false }

ZStack {
    Rect().fill("#242424").frame(width: 120, height: 60)
    if visible {
        ZStack {
            Rect().fill("#cc6633").frame(width: 50, height: 24)
            Rect().fill("#003399").frame(width: 20, height: 10)
        }.frame(width: 50, height: 24)''' + transition + '''
    }
}.frame(width: 160, height: 80)
'''


def replay_exit(swift, native, name, body, first=()):
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        source = root / "exit.loom"
        source.write_text(body)
        source.with_suffix(".mock.json").write_text(json.dumps(dict(
            width=160, height=80,
            actions=[{"advance": 300}, *first, {"handle": {"name": "hide", "args": []}},
                     {"advance": 50}, {"advance": 100}, {"advance": 150}, {"advance": 200}])))
        bundle = root / "0"
        subprocess.run([swift, "prepare", source, bundle], check=True)
        row = dict(bundle=str(bundle), page=str(source), recorded=True)
        folder = root / "projection/0"
        folder.mkdir(parents=True)
        prepare(swift, row, folder, root / "telegram/profile")
        results = page(row, swift, native, 60, root)
        for scale in ("1", "2"):
            frame = results[scale]
            if (frame["status"] != "equal" or frame.get("unboundMedia")
                    or frame["nonuniformFrames"] != frame["steps"] or frame["steps"] < 7):
                raise ValueError(f"{name} at {scale}x: {frame}")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
