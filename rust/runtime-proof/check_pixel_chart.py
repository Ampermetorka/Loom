import json
from pathlib import Path
import sys
import tempfile

from check_pixel_focus_calls import compare


def check(swift, native):
    with tempfile.TemporaryDirectory() as temp:
        source = Path(temp) / "pie.loom"
        source.write_text('''state shown = ["two"]
Chart(type: .pie, series: [["id": "one", "values": [1, 3, 4]], ["id": "two", "values": [6, 5, 1]]], visible: shown)
''')
        source.with_suffix(".mock.json").write_text(json.dumps(dict(
            width=280, height=270, scenarios={"both": {"state": {"shown": ["one", "two"]}}})))
        compare(swift, native, source)


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
