import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from pixels import page, visible
from replay import prepare
from sample_pictures import landscape

SEGMENTS = ('''state tab = 0
state at = null
state none = false
state wide = 200
VStack(spacing: 6) {
    Segments(titles: ["Day", "Night", "Dusk"], selected: tab).id("plain").onChange { tab = newValue }.frame(width: 240, height: 40)
    Segments(titles: ["Day", "Night", "Dusk"], selected: tab, compact: true).frame(width: 211, height: 30)
    Segments(titles: ["All 12", "People", "Groups"], selected: none ? -1 : tab, overlapping: true)
    Segments(titles: ["Day", "Night", "Dusk"], selected: tab, position: at).disabled(true).background("#3a86ff").frame(width: 240, height: 40)
    Segments(titles: ["Posts", "Media", "Files", "Links", "Voice", "Music", "Groups"], selected: tab, fit: true).id("wide").onChange { tab = newValue }.frame(width: wide)
}.frame(width: 300, height: 260).background(.background)
''', '''test "a choice slides, turns back and brings a hidden title into view" {
    select("plain", 2)
    advance(100)
    select("plain", 0)
    advance(400)
    set(at: 0.25)
    set(at: 1.6)
    set(at: null)
    set(none: true)
    set(none: false)
    select("wide", 6)
    set(wide: 300)
    set(wide: 120)
}
''', (300, 260))

ICONS = ('''state tab = 0
state icons = ["reply"]
VStack(spacing: 8) {
    Segments(titles: [["id": "a", "title": "Posts"], ["id": "b", "title": "Gifts", "icons": icons]], selected: tab).id("titles").onChange { tab = newValue }.frame(width: 280, height: 40)
    Segments(titles: [["id": "a", "title": "Posts", "icons": icons], ["id": "b", "title": "Gifts"]], selected: tab, overlapping: true)
}.frame(width: 320, height: 120).background(.background)
''', '''test "icons come and go" {
    set(icons: ["reply", "audio"])
    advance(100)
    set(icons: ["audio"])
    advance(100)
    set(icons: [])
    advance(100)
    select("titles", 1)
}
''', (320, 120))

STEPS = ('''state step = 1
state off = false
VStack(spacing: 8) {
    StepSlider(value: step, steps: ["S", "M", "L", "XL"], markers: [11, 15]).disabled(off).frame(width: 260, height: 70)
    StepSlider(value: step, steps: ["Low", "", "High", "Top"]).tint("#ff3b30").frame(width: 261, height: 60)
    StepSlider(value: step, steps: range(80)).frame(width: 200, height: 60)
    StepSlider(value: step, steps: ["Off", "Until I turn it back on", "Never ever"]).frame(width: 260, height: 60)
    StepSlider(value: step, steps: ["Off", "Until I turn it", "On"]).frame(width: 180, height: 60)
    StepSlider(value: step, steps: [["title": "Low", "image": "audio"], ["title": "", "image": "audio"], ["title": "High", "image": "star.fill"], ["title": "Top", "image": "audio"]]).tint("#ff3b30").frame(width: 261, height: 60)
}.frame(width: 320, height: 426).background(.background)
''', '''test "steps follow the value" {
    set(step: 3)
    advance(50)
    set(step: 0)
    set(off: true)
}
''', (320, 426))

TABS = ('''meta tabGroup = "tabs"
meta tabGroupState = "group"
state tabs = ["a", "b", "c", "d"]
state group = ["selected": 0, "reorder": false, "hidden": false]
ZStack(alignment: .topLeading) {
    ZStack(alignment: .topLeading) {
        for i in range(count(tabs)) key tabs[i] {
            Text("Tab " + tabs[i]).font(size: 13).frame(width: 80, height: 40).margin(leading: i * 90, top: 4).id("tabs.item." + tabs[i])
        }
    }.id("tabs.items").frame(width: 400, height: 48)
}.id("tabs").frame(width: 400, height: 48).background(.background)
''', '''test "the marker follows the choice" {
    set(group: ["selected": 2, "reorder": false, "hidden": false])
    advance(100)
    set(group: ["selected": 1, "reorder": false, "hidden": false])
    advance(500)
    set(tabs: ["b", "a", "c", "d"], group: ["selected": 0, "reorder": true, "hidden": false])
    set(tabs: ["b", "c", "d"])
    set(group: ["selected": 2, "reorder": false, "hidden": true])
    set(group: ["selected": 2, "reorder": false, "hidden": false])
}
''', (400, 48))


def pictures(root):
    for mode in ("day", "night"):
        folder = root / mode
        folder.mkdir(parents=True)
        for name in ("reply", "audio"):
            (folder / name.encode().hex()).write_bytes(landscape(name, mode, 2))
    os.environ["LOOM_PROOF_PICTURE_CATALOG"] = str(root)


def check(swift, native):
    for name, (text, test, (width, height)) in dict(segments=SEGMENTS, icons=ICONS, steps=STEPS, tabs=TABS).items():
        for scenario in ({}, {"theme": "dark"}, {"direction": "rtl"}):
            with tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                pictures(root / "pictures")
                source = root / f"{name}.loom"
                source.write_text(text)
                source.with_suffix(".mock.json").write_text(json.dumps(dict(
                    width=width, height=height, scenarios={"case": scenario})))
                source.with_suffix(".test.loom").write_text(test)
                bundle = root / "bundles/0"
                subprocess.run([swift, "prepare", source, bundle], check=True)
                row = dict(page=str(source), recorded=True, bundle=str(bundle))
                folder = root / "projection/0"
                folder.mkdir(parents=True)
                prepare(swift, row, folder, root / "telegram/profile")
                result = page(row, swift, native, 120, root)
                if result["status"] != "equal" or not visible(result):
                    raise ValueError((name, scenario, result))


if __name__ == "__main__":
    check(*(Path(argument).resolve() for argument in sys.argv[1:]))
