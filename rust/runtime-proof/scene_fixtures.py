import json


NAMES = ["Marta Kowalska", "Deniz", "Olga Petrova", "Liam", "Noor Haddad", "Jonas Weber", "Aiko", "Sofia Marin", "Tariq", "Elena V.", "Pavel", "Chloé Dubois", "Ravi Patel", "Hanna", "Luca Bianchi", "Yusuf", "Ines", "Mateo Cruz", "Zoë", "Anders"]
WORDS = ["the", "meeting", "moved", "to", "Thursday", "so", "please", "check", "your", "calendar", "and", "bring", "photos", "from", "last", "weekend", "because", "everyone", "asked", "about", "that", "bridge", "near", "station", "where", "we", "found", "great", "coffee", "привет", "завтра", "в", "девять", "makemake", "extraordinarily", "long", "words", "wrap", "nicely", "عندما", "نلتقي", "🎉", "👍🏽", "日本語", "テスト", "ok", "yes", "maybe", "later", "tonight"]
EMOJI = ["😀", "😂", "🥰", "😎", "🤔", "😭", "🔥", "❤️", "👍", "🎉", "🐻", "🦊", "🍕", "🍓", "⚽️", "🚗", "✈️", "🌈", "💡", "🎸", "👩‍💻", "🏳️‍🌈", "🇧🇷", "👨‍👩‍👧", "🧑🏽‍🚀", "🐙", "🌵", "🍩", "🏆", "🎧"]
DAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Yesterday", "Today"]
MASK = (1 << 64) - 1
STEP = 0x9E3779B97F4A7C15


class Scene:
    def __init__(self, seed):
        self.state = seed + STEP

    def next(self):
        self.state = x = (self.state + STEP) & MASK
        x = (x ^ (x >> 30)) * 0xBF58476D1CE4E5B9 & MASK
        x = (x ^ (x >> 27)) * 0x94D049BB133111EB & MASK
        return x ^ (x >> 31)

    def number(self, low, high):
        return low + self.next() % (high - low)

    def pick(self, items):
        return items[self.next() % len(items)]

    def unit(self):
        return (self.next() >> 11) / (1 << 53)

    def chance(self, probability):
        return self.unit() < probability

    def level(self):
        level = int(self.unit() * 100 + 0.5) / 100
        return int(level) if level.is_integer() else level

    def sentence(self, low, high):
        return " ".join(self.pick(WORDS) for _ in range(self.number(low, high)))

    def time(self):
        return f"{self.number(0, 24):02}:{self.number(0, 60):02}"

    def reaction(self, i):
        return dict(id=i, emoji=EMOJI[i % 12], count=self.number(1, 240), mine=self.chance(0.2))

    def rich_text(self):
        text = self.sentence(3, 46)
        if self.chance(0.2):
            text += f" **{self.sentence(1, 4)}**"
        if self.chance(0.12):
            text += f" [link](https://example.com/{self.number(0, 999)})"
        if self.chance(0.1):
            text += f" `let x = {self.number(0, 99)}`"
        if self.chance(0.06):
            text += f" ||{self.sentence(2, 5)}||"
        return text

    def photo(self):
        return f"photo:{self.number(0, 4000)}"

    def message(self, i, kind, day):
        roll = self.unit()
        if not kind:
            choices = [(0.52, "text"), (0.64, "photo"), (0.74, "album"), (0.82, "voice"),
                       (0.90, "file"), (0.95, "sticker"), (1, "link")]
            kind = next(name for limit, name in choices if roll < limit)
        out = self.chance(0.35)
        caption = kind in ("text", "link") or (kind != "sticker" and self.chance(0.4))
        quote = dict(sender=self.pick(NAMES), text=self.sentence(4, 14)) if self.chance(0.18) else None
        link = None
        if kind == "link":
            link = dict(site="Example News", title=self.sentence(5, 11), text=self.sentence(12, 28), photo=self.photo())
        return dict(id=i, kind="text" if link else kind, out=out, head=self.chance(0.5), tail=self.chance(0.5),
                    sender=self.pick(NAMES), hue=self.number(0, 360), text=self.rich_text() if caption else "",
                    quote=quote, link=link, photos=[self.photo() for _ in range(4)], height=self.number(140, 360),
                    file=f"Quarterly report {self.number(1, 900)} final version.pdf", size=self.number(2, 90),
                    progress=1 if self.chance(0.6) else self.level(), playing=False, peaks=[self.level() for _ in range(60)],
                    duration=f"0:{self.number(10, 59)}",
                    reactions=[self.reaction(j) for j in range(self.number(1, 6))] if self.chance(0.35) else [],
                    edited=self.chance(0.1), time=self.time(), day=DAYS[day])

    def messages(self, count, first=1, kinds=None):
        return [self.message(i + first, self.pick(kinds) if kinds else None, i * 8 // count) for i in range(count)]

    def span(self, i):
        text = self.sentence(3, 16) + " "
        styles = [{}, dict(weight="semibold"), dict(italic=True), dict(code=True),
                  dict(link=f"https://example.com/{i}"), dict(strike=True), dict(background="accent@0.15")]
        return dict(text=text, **styles[i % 7])

    def article(self, i):
        code = "\n".join(f'    let value{j} = compute({self.number(0, 999)}, "{self.pick(WORDS)}")'
                       for j in range(self.number(3, 9)))
        return dict(id=i, sender=self.pick(NAMES), hue=self.number(0, 360), time=self.time(),
                    spans=[self.span(j) for j in range(self.number(20, 60))],
                    code=[dict(text=code, mono=True, quote=dict(id=f"code{i}", code=True, header="Swift"))],
                    reactions=[self.reaction(j) for j in range(self.number(2, 8))])

    def emoji_message(self, i):
        spans = [dict(text=self.pick(EMOJI), emoji=f"emoji:{self.number(0, 48)}") if self.chance(0.5)
                 else dict(text=self.sentence(1, 6) + " ") for _ in range(self.number(12, 70))]
        return dict(id=i, sender=self.pick(NAMES), hue=self.number(0, 360), time=self.time(), spans=spans, reactions=[])

    def chat(self, i):
        group = self.chance(0.4)
        return dict(id=i, order=i, title=self.pick(NAMES) + (f" team {i}" if group else ""), hue=self.number(0, 360),
                    online=self.chance(0.3), secret=self.chance(0.04), verified=self.chance(0.1), muted=self.chance(0.25),
                    sent=self.chance(0.4), read=self.chance(0.6), time=self.time(), typing="",
                    author=self.pick(NAMES) if group else "", text=self.sentence(4, 24), mention=self.chance(0.05),
                    unread=self.number(1, 2400) if self.chance(0.4) else 0, pinned=i < 4)

    def chats(self, count):
        return [self.chat(i) for i in range(count)]

    def tiles(self, count, section=0):
        tiles = []
        for i in range(1, count + 1):
            if section and i % section == 1:
                title = f"{DAYS[i // section % 7]}, {i // section + 1}"
                tiles.append(dict(id=1000000 + i, header=True, title=title, photo="", hue=0, video=False,
                                  duration="", caption=""))
            tiles.append(dict(id=i, header=False, title="", photo=f"photo:{i % 4000}", hue=self.number(0, 360),
                              video=self.chance(0.25), duration=f"0:{self.number(10, 59)}", caption=self.sentence(6, 24)))
        return tiles

    def items(self, count, section, animated):
        items = []
        for i in range(count):
            header = section > 0 and i % section == 0
            items.append(dict(id=i, header=header, title=f"Set {i // section + 1}" if header else self.pick(EMOJI),
                              animated=not header and self.chance(animated), bounce=0, hue=self.number(0, 48),
                              premium=self.chance(0.15), tags=self.sentence(3, 6).lower()))
        return items

    def result(self, i):
        kind = "header" if i % 40 == 0 else self.pick(["link", "link", "file", "file", "media"])
        return dict(id=i, kind=kind, title=f"SECTION {i // 40 + 1}" if kind == "header" else self.sentence(3, 9),
                    text=self.sentence(6, 22), url=f"https://example.com/articles/{i}/a-very-long-path-that-truncates",
                    photo=self.photo(), photos=[self.photo() for _ in range(4)], hue=self.number(0, 360),
                    ext=self.pick(["PDF", "ZIP", "MP3", "KEY"]), progress=1 if self.chance(0.7) else 0.3)

    def speakers(self, count):
        return [dict(id=i, name=NAMES[i % len(NAMES)], hue=self.number(0, 360), level=0.1) for i in range(count)]

    def stories(self):
        return [dict(id=i, name=NAMES[i % len(NAMES)], hue=self.number(0, 360), count=self.number(1, 12),
                     unseen=self.number(0, 4), loading=i % 6 == 5) for i in range(24)]


SCENES = {
    "chatlist-live": (21, 420, lambda s: dict(chats=s.chats(3000))),
    "chatlist-reorder": (22, 420, lambda s: dict(chats=s.chats(600))),
    "chatlist-folders": (23, 420, lambda s: dict(all=s.chats(400), people=s.chats(300), groups=s.chats(300), channels=s.chats(300))),
    "chatlist-hover-sweep": (24, 480, lambda s: dict(chats=s.chats(500))),
    "still-spinner": (25, 420, lambda s: dict(chats=s.chats(3000))),
    "chat-fling-live": (1, 960, lambda s: dict(messages=s.messages(10000))),
    "chat-stream-burst": (2, 960, lambda s: dict(messages=s.messages(3000), answer=[])),
    "chat-history-prepend": (3, 960, lambda s: dict(messages=s.messages(4000, first=100000))),
    "chat-selection": (4, 960, lambda s: dict(messages=s.messages(800))),
    "chat-glass-chrome": (5, 960, lambda s: dict(messages=s.messages(5000))),
    "chat-context-menu": (6, 960, lambda s: dict(messages=s.messages(5000))),
    "chat-rich-text": (7, 960, lambda s: dict(messages=[s.article(i) for i in range(1, 501)])),
    "chat-albums-loading": (8, 960, lambda s: dict(messages=s.messages(900, kinds=["album", "album", "photo", "text"]))),
    "voice-playback": (9, 960, lambda s: dict(messages=s.messages(500, kinds=["voice", "voice", "text", "file"]), speakers=s.speakers(8))),
    "nested-cards": (71, 760, lambda s: dict(orders=[s.result(i) for i in range(800)])),
    "chatlist-animated-rows": (72, 520, lambda s: dict(chats=s.chats(600))),
    "push-while-streaming": (73, 520, lambda s: dict(chats=s.chats(500), messages=s.messages(1500), answer=[])),
    "player-morph-glass": (74, 520, lambda s: dict(chats=s.chats(500), peaks=[s.level() for _ in range(90)])),
    "gift-grid-live": (75, 860, lambda s: dict(items=s.items(1000, 0, 1))),
    "chat-emoji-wall": (76, 760, lambda s: dict(messages=[s.emoji_message(i) for i in range(1, 601)])),
    "chat-open-cold": (77, 960, lambda s: dict(chats=s.chats(500), messages=s.messages(500))),
    "media-grid-fling": (51, 1800, lambda s: dict(items=s.tiles(20000, 90))),
    "media-grid-zoom": (52, 1800, lambda s: dict(items=s.tiles(2000))),
    "media-viewer-morph": (53, 1800, lambda s: dict(items=s.tiles(1200))),
    "profile-parallax": (54, 460, lambda s: dict(items=s.tiles(900))),
    "stories-collapse": (55, 460, lambda s: dict(stories=s.stories(), chats=s.chats(500))),
    "search-typing": (31, 520, lambda s: dict(chats=s.chats(600), messages=s.messages(1600, kinds=["text"]))),
    "search-results-fling": (32, 520, lambda s: dict(results=[s.result(i) for i in range(1000)])),
    "emoji-picker-fling": (41, 520, lambda s: dict(items=s.items(4500, 110, 0.35))),
    "sticker-grid-fling": (42, 520, lambda s: dict(items=s.items(1500, 26, 1))),
    "emoji-search-morph": (43, 520, lambda s: dict(items=s.items(1800, 0, 0))),
    "modal-over-list": (61, 520, lambda s: dict(chats=s.chats(500), people=s.chats(700))),
    "theme-switch": (62, 1500, lambda s: dict(chats=s.chats(400), messages=s.messages(500))),
    "window-resize": (63, 1500, lambda s: dict(chats=s.chats(300), messages=s.messages(500), photos=s.tiles(300))),
    "sidebar-drag-reflow": (64, 1500, lambda s: dict(chats=s.chats(400), messages=s.messages(700, kinds=["text", "text", "text", "link", "photo"]))),
    "everything-window": (65, 2048, lambda s: dict(chats=s.chats(500), messages=s.messages(5000), photos=s.tiles(600),
                                                  speakers=s.speakers(5), stickers=s.items(400, 0, 1))),
}


def write_scene(folder, name):
    seed, width, make = SCENES[name]
    data = dict(state=make(Scene(seed)), width=width, height=1360)
    if name == "chatlist-live":
        data["update"] = dict(connection="Connecting")
    (folder / (name + ".mock.json")).write_text(json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(",", ":")), encoding="utf-8")
