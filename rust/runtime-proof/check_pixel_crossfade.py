import json
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch

from check_pixel_focus_calls import compare
from sample_pictures import landscape


def check(swift, native):
    with tempfile.TemporaryDirectory() as temp, patch.dict("os.environ", LOOM_PROOF_PICTURE_CATALOG=temp):
        root = Path(temp)
        for scale in (1, 2):
            folder = root / "bundles/0" / str(scale) / "day"
            folder.mkdir(parents=True)
            for name in ("icon.read", "icon.chat"):
                (folder / name.encode().hex()).write_bytes(landscape(name, "day", scale))
        source = root / "tint.loom"
        source.write_text('''state changed = false
on swap() { changed = true }
ZStack {
    Rect().fill("#194673").frame(width: 140, height: 68)
    Image(changed ? "icon.chat" : "icon.read").tint(changed ? "#ff3b30" : "#007aff")
        .frame(width: 32, height: 32).crossfade(0.2)
}
''')
        source.with_suffix(".mock.json").write_text(json.dumps(dict(
            width=160, height=80, actions=[{"advance": 300}, {"handle": {"name": "swap"}},
                                          {"advance": 50}, {"advance": 250}])))
        compare(swift, native, source)


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
