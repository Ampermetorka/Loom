from pathlib import Path
import json
import subprocess
import sys
import tempfile

from pixels import page, visible
from replay import prepare

STRIP = '''import scroll
state selected = "r0"
state x = 0
state writes = 0
component Tab(name, active) {
    ZStack(alignment: .topLeading) {
        Rect().fill("#003399").frame(width: 36, height: 36).opacity(active ? 1 : 0).animation(duration: 0.2, curve: "easeOut")
        Rect().fill("#33cc66").frame(width: 6, height: 6)
    }.frame(width: 36, height: 36).id("tab." + name)
}
on pick(id) { selected = id }
on jump() { scroll.toOffset("strip", 200, false) }
on travel() { scroll.toOffset("strip", 200) }
VStack(alignment: .leading, spacing: 0) {
    ScrollView(.horizontal, offset: $x, reveal: "tab." + selected, justify: .center) {
        List(.horizontal, spacing: 0) {
            for row in range(40) key row { Tab(name: "r" + row, active: selected == "r" + row) }.rowHeight(36)
        }.frame(height: 36)
    }.onChange { writes += 1 }.id("strip").frame(width: 360, height: 36)
    Rect().fill("#cc3300").frame(width: x / 4, height: 4)
    Rect().fill("#663399").frame(width: writes * 4, height: 4)
}.frame(width: 360, height: 44, alignment: .topLeading).background("#ffffff")
'''

PAGER = '''state shown = 0
on pick(page) { shown = page }
Pager(selection: shown) {
    for ink in ["#cc3300", "#339900", "#0066cc", "#663399"] key ink {
        ZStack { Rect().fill(ink).frame(width: 120, height: 40) }.fillWidth().fillHeight()
    }
}.frame(width: 360, height: 44).background("#ffffff")
'''


def check(swift, native):
    failures = {}
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        cases = dict(
            near=(STRIP, "r0", "r6"), middle=(STRIP, "r0", "r15"), far=(STRIP, "r0", "r39"),
            jump=(STRIP, "r0", "r39", ("jump",)), travel=(STRIP, "r0", "r39", ("travel",)),
            next_page=(PAGER, 0, 1), far_page=(PAGER, 0, 3), turned_page=(PAGER, 0, 3, ("pick", 1)),
        )
        for index, (name, (text, first, chosen, *between)) in enumerate(cases.items()):
            source = root / f"{name}.loom"
            source.write_text(text)
            call = lambda name, *values: {"handle": {"name": name, "args": values}}
            waits = [{"advance": time} for time in (16, 34, 100, 300)]
            actions = [{"advance": 300}, call("pick", chosen), *waits[:2], *(call(*step) for step in between),
                       *waits, call("pick", first), *waits]
            size = dict(width=360, height=44, actions=actions)
            scenarios = {"rtl": {"direction": "rtl", "actions": actions}}
            source.with_suffix(".mock.json").write_text(json.dumps(dict(size, scenarios=scenarios)))
            bundle = root / f"bundles/{index}"
            subprocess.run([swift, "prepare", source, bundle], check=True)
            row = dict(page=str(source), recorded=True, bundle=str(bundle))
            folder = root / f"projection/{index}"
            folder.mkdir(parents=True)
            prepare(swift, row, folder, root / "telegram/profile")
            result = page(row, swift, native, 60, root)
            if result["status"] != "equal" or not visible(result):
                failures[name] = result
    if failures:
        raise ValueError(failures)


if __name__ == "__main__":
    check(*(Path(argument).resolve() for argument in sys.argv[1:]))
