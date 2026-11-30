"""Pictures for the chat pictures demo agent (meadow-photos-dev): drawn here, no photos, no real content.

Each name in DRAWN is a made-up co-op photo: sky, sun and field rows in its own colours, with its number in big
digits. "pd-missing" is a picture whose data is gone (a PNG header and no image), so the chat shows
"Picture not available". gen.picture draws these instead of reading scripts/demo/pictures/.
"""
import struct, zlib
from functools import lru_cache

FONT = {  # 3x5 digits
    "0": "111101101101111", "1": "010110010010111", "2": "111001111100111", "3": "111001111001111",
    "4": "101101111001001", "5": "111100111001111", "6": "111100111101111", "7": "111001001001001",
    "8": "111101111101111", "9": "111101111001111", "/": "001001010100100",
}

# (sky top, sky bottom, field a, field b, sun)
PALETTES = [
    ((120, 170, 230), (225, 236, 245), (96, 150, 70), (130, 180, 90), (255, 214, 120)),
    ((245, 170, 120), (252, 226, 190), (150, 130, 60), (190, 165, 80), (255, 240, 200)),
    ((70, 90, 160), (190, 170, 210), (60, 110, 80), (85, 140, 100), (250, 230, 240)),
    ((150, 200, 220), (235, 245, 240), (170, 140, 70), (120, 160, 70), (255, 250, 220)),
    ((200, 120, 140), (250, 210, 190), (110, 120, 60), (150, 150, 70), (255, 220, 170)),
]


def _span(row, x0, x1, w, c):
    x0, x1 = max(0, x0), min(w, x1)
    if x1 > x0:
        row[x0 * 3:x1 * 3] = bytes(c) * (x1 - x0)


def draw(w, h, palette, label):
    sky0, sky1, fa, fb, sun = PALETTES[palette % len(PALETTES)]
    horizon = int(h * 0.58)
    cx, cy, r = int(w * 0.72), int(h * 0.3), max(8, min(w, h) // 9)
    cell = max(4, min(w // (len(label) * 4 + 4), h // 9))
    lw, lh = len(label) * 4 * cell - cell, 5 * cell
    lx0, ly0 = max(cell, w // 14), max(cell, h // 12)
    band = max(6, h // 28)
    raw = bytearray()
    for y in range(h):
        if y < horizon:
            k = y / max(1, horizon)
            c = tuple(int(a + (b - a) * k) for a, b in zip(sky0, sky1))
        else:
            c = fa if ((y - horizon) // band) % 2 == 0 else fb
        row = bytearray(bytes(c) * w)
        dy = y - cy
        if y < horizon and abs(dy) <= r:
            dx = int((r * r - dy * dy) ** 0.5)
            _span(row, cx - dx, cx + dx, w, sun)
        ly = y - ly0
        if 0 <= ly < lh:
            for i, ch in enumerate(label):
                bits = FONT.get(ch)
                if not bits:
                    continue
                for bx in range(3):
                    if bits[(ly // cell) * 3 + bx] == "1":
                        x = lx0 + (i * 4 + bx) * cell
                        _span(row, x, x + cell, w, (255, 255, 255))
        if y < 4 or y >= h - 4:
            _span(row, 0, w, w, (250, 250, 250))
        else:
            _span(row, 0, 4, w, (250, 250, 250))
            _span(row, w - 4, w, w, (250, 250, 250))
        raw += b"\x00" + row
    return _png(w, h, zlib.compress(bytes(raw), 6))


def _chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)


def _png(w, h, idat):
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    out = b"\x89PNG\r\n\x1a\n" + _chunk(b"IHDR", ihdr)
    if idat is not None:
        out += _chunk(b"IDAT", idat)
    return out + _chunk(b"IEND", b"")


DRAWN = {"pd-upload": (1600, 1000, 0, "1")}
for _k, (_w, _h) in enumerate([(2400, 800), (700, 1400), (1200, 1200), (300, 200), (1920, 1080)]):
    DRAWN[f"pd-test-{_k + 1}"] = (_w, _h, _k, f"{_k + 1}/5")
for _k in range(11):
    DRAWN[f"pd-market-{_k + 1}"] = (800, 600, _k, str(_k + 1))
for _k in range(5):
    DRAWN[f"pd-fixture-{_k + 1}"] = (1000, 700, _k + 2, str(_k + 1))
DRAWN["pd-feed-ok"] = (900, 600, 3, "1")


@lru_cache(maxsize=None)
def png(name):
    """The PNG bytes of a demo picture; "pd-missing" has no image data."""
    if name == "pd-missing":
        return _png(900, 600, None)
    w, h, p, label = DRAWN[name]
    return draw(w, h, p, label)


def known(name):
    return name == "pd-missing" or name in DRAWN


TURNS = [
    ("u", "The upload preview crops this photo on the news screen. Here it is as the member sent it.", ["pd-upload"]),
    ("a", "Thanks. It is 1600 x 1000, so the preview's square crop cuts the sides. Do you have more test photos in other shapes?"),
    ("u", "Five from the co-op test set: a panorama, a tall one, a square one, a tiny thumbnail and a 16:9 one.",
     ["pd-test-1", "pd-test-2", "pd-test-3", "pd-test-4", "pd-test-5"]),
    ("a", "Good set. The panorama and the tall one show the crop problem most; the 300 x 200 one must not be scaled up."),
    ("u", "And all eleven photos from Saturday's market, for the gallery page.", [f"pd-market-{k}" for k in range(1, 12)]),
    ("a", "Eleven is more than one row holds. I'll check the gallery fixtures in the app first."),
    ("readimg", "MeadowTests/Fixtures/upload-wide.png", "pd-fixture-1"),
    ("readimg", "MeadowTests/Fixtures/upload-tall.png", "pd-fixture-2"),
    ("a", "Both fixtures match the member's photos. Now the three snapshots of the fixed preview."),
    ("readimg", "MeadowTests/Snapshots/preview-wide.png", "pd-fixture-3"),
    ("readimg", "MeadowTests/Snapshots/preview-tall.png", "pd-fixture-4"),
    ("readimg", "MeadowTests/Snapshots/preview-square.png", "pd-fixture-5"),
    ("a", "The preview now fits each photo inside the frame instead of cropping it. All three snapshots look right."),
    ("u", "One more thing: a photo in an old news post does not load anymore.", ["pd-feed-ok", "pd-missing"]),
    ("a", '''The second photo of that post has no image data left; the upload stopped half way. The first one is fine.

I'll make the feed show a placeholder for a photo it cannot read, so the post still opens.'''),
]
