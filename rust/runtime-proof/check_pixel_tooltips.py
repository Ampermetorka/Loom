from pathlib import Path
import json
import subprocess
import sys
import tempfile

from pixels import page
from replay import prepare

SCALES = (1, 1.25, 1.5, 2)
TILE = 'Rect().fill("#7799bb").frame(width: {}, height: {})'
TEXTS = {
    "word": "Reply",
    "wrapped": "Messages in this chat arrive without a sound until tomorrow morning at nine",
    "one long word": "Donaudampfschifffahrtsgesellschaftskapitaenswitwenrentenauszahlungsstelle",
    "own lines": "First\nThe second line\n\nFourth",
    "more than twenty lines": "\n".join(f"Line {n}" for n in range(1, 25)),
    "Hebrew": "הודעה חדשה",
    "wrapped Arabic": "تصل الرسائل في هذه الدردشة بدون صوت حتى صباح الغد في الساعة التاسعة",
    "Latin first": "Zoom הגדלה 125%",
    "Hebrew first": "הגדלה Zoom 125%\nLatin line",
    "digits": "12:30",
    "emoji": "Love \u2764\ufe0f \U0001f600 it",
}


def views(size, points, texts=TEXTS.items()):
    for name, text in texts:
        yield name, TILE.format(*size) + f".tooltip({json.dumps(text, ensure_ascii=False)})", size, points, 2 * len(points)


def pages():
    wide, narrow = (360, 340), (88, 72)
    corners = [(0, 0), (180, 100), (359, 5), (355, 335), (2, 338)]
    for theme in ("light", "dark"):
        for name, *rest in views(wide, corners):
            yield f"{name}, {theme}", *rest, dict(theme=theme)
    words = [(name, TEXTS[name]) for name in ("word", "wrapped", "Hebrew")]
    for name, *rest in views(narrow, [(1, 1), (44, 30), (86, 70)], words):
        yield f"{name}, small window", *rest, {}
    for name, *rest in views(wide, corners[1:2], words):
        yield f"{name}, right to left", *rest, dict(direction="rtl")
    tiles = " ".join(TILE.format(width, 80) + tip for width, tip in ((60, '.tooltip("Red")'), (60, '.tooltip("Green")'), (40, "")))
    yield "neighbours", f"HStack(spacing: 0) {{ {tiles} }}", (160, 80), [(10, 10)], 5, {}


def test(points, moves):
    lines = []
    for x, y in points:
        lines += [f'test "{x} {y}" {{', f"    hover({x}, {y})", "    advance(900)", "    advance(200)"]
        for x, y in moves:
            lines += [f"    hover({x}, {y})", "    advance(40)"]
        lines += ["    advance(9000)", "    advance(1200)", "}"]
    return "\n".join(lines) + "\n"


def check(swift, native):
    failed, count = [], 0
    for name, body, (width, height), points, tips, facts in pages():
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "tooltip.loom"
            source.write_text(f"VStack(spacing: 0) {{ {body} }}.frame(width: {width}, height: {height})\n", encoding="utf-8")
            source.with_suffix(".mock.json").write_text(json.dumps(dict(facts, width=width, height=height)))
            moves = [(70, 10), (150, 10), (70, 10)] if name == "neighbours" else []
            source.with_suffix(".test.loom").write_text(test(points, moves))
            bundle = root / "bundles/0"
            folder = root / "projection/0"
            folder.mkdir(parents=True)
            subprocess.run([swift, "prepare", source, bundle], check=True)
            row = dict(page=str(source), recorded=True, bundle=str(bundle))
            prepare(swift, row, folder, root / "telegram/profile")
            result = page(row, swift, native, 600, root, scales=SCALES)
            count += 1
            drawn = [result[str(scale)].get("nonuniformFrames") for scale in SCALES]
            print(name, result["status"], drawn, flush=True)
            if result["status"] != "equal" or drawn != [tips] * len(SCALES):
                failed.append((name, result))
    if failed:
        raise ValueError(failed)
    print(f"{count} pages equal at {', '.join(map(str, SCALES))}")


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
