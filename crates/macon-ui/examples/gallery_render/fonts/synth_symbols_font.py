#!/usr/bin/env python3
"""Build `MaconGallerySymbols.ttf`: the few symbol glyphs that macon-ui icons draw as text and that
Be Vietnam Pro does not have (see `crates/macon-ui/src/icons.rs`, `Icon::glyph`).

Synthetic: every outline is computed here from circles, rectangles and triangles; no upstream font
data. Licence: the repository's (MIT OR Apache-2.0). Output is byte-reproducible (fixed timestamps).

    python synth_symbols_font.py [out.ttf]     (needs fontTools; tested with 4.65)

Vertical metrics copy Be Vietnam Pro (UPM 1000, ascent 1000, descent -265) so a glyph drawn from this
fallback font sits on the same line box; shapes are centred on the line box centre (y = 368) and the
advance centre (x = 500), because `Icon::paint` centres the measured text box in the icon rect.

Covered: U+2193 U+25B8 U+25BE U+25CB U+25CF U+25D0 U+2713 U+2715 U+2315. Not covered: U+2318 (no
gallery scene uses `Icon::Command`); U+00D7 comes from Be Vietnam Pro itself.
"""
import math
import sys

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

UPM = 1000
ADVANCE = 1000
CX, CY = 500, 368
FIXED_TIME = 3_000_000_000  # seconds since 1904-01-01 (2099); any fixed value keeps the bytes stable


def area(points):
    return sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1])) / 2


def contour(pen, points, hole=False):
    """Draw one closed contour: outer contours clockwise (TrueType), holes counter-clockwise."""
    pts = [(round(x), round(y)) for x, y in points]
    clockwise = area(pts) < 0
    if clockwise == hole:
        pts.reverse()
    pen.moveTo(pts[0])
    for p in pts[1:]:
        pen.lineTo(p)
    pen.closePath()


def circle(cx, cy, r, n=96, start=0.0, sweep=2 * math.pi):
    full = abs(sweep - 2 * math.pi) < 1e-9
    count = n if full else n // 2 + 1
    step = sweep / (count if full else count - 1)
    return [(cx + r * math.cos(start + i * step), cy + r * math.sin(start + i * step)) for i in range(count)]


def bar(x0, y0, x1, y1, width):
    """Rectangle of thickness `width` around the segment (x0, y0)-(x1, y1)."""
    dx, dy = x1 - x0, y1 - y0
    length = math.hypot(dx, dy)
    nx, ny = -dy / length * width / 2, dx / length * width / 2
    return [(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)]


def glyph(draw):
    pen = TTGlyphPen(None)
    draw(pen)
    return pen.glyph()


def notdef(pen):
    contour(pen, [(100, 0), (100, 740), (600, 740), (600, 0)])
    contour(pen, [(160, 60), (160, 680), (540, 680), (540, 60)], hole=True)


def ring(pen, cx=CX, cy=CY, r=250, stroke=70):
    contour(pen, circle(cx, cy, r))
    contour(pen, circle(cx, cy, r - stroke), hole=True)


def half_circle(pen):
    ring(pen)
    # Left half of the hole, touching the ring's inner edge: fills the left half (U+25D0).
    contour(pen, circle(CX, CY, 180, start=math.pi / 2, sweep=math.pi))


def search(pen):
    cx, cy, r, stroke = CX - 60, CY + 60, 170, 70
    ring(pen, cx, cy, r, stroke)
    d = r / math.sqrt(2)
    contour(pen, bar(cx + d, cy - d, cx + d + 190, cy - d - 190, 80))


GLYPHS = {
    0x25CF: ("uni25CF", lambda pen: contour(pen, circle(CX, CY, 250))),
    0x25CB: ("uni25CB", ring),
    0x25D0: ("uni25D0", half_circle),
    0x25B8: ("uni25B8", lambda pen: contour(pen, [(CX - 140, CY + 170), (CX + 160, CY), (CX - 140, CY - 170)])),
    0x25BE: ("uni25BE", lambda pen: contour(pen, [(CX - 170, CY + 140), (CX + 170, CY + 140), (CX, CY - 160)])),
    0x2713: (
        "uni2713",
        lambda pen: (
            contour(pen, bar(CX - 250, CY + 10, CX - 80, CY - 160, 80)),
            contour(pen, bar(CX - 108, CY - 188, CX + 250, CY + 230, 80)),
        ),
    ),
    0x2715: (
        "uni2715",
        lambda pen: (
            contour(pen, bar(CX - 210, CY + 210, CX + 210, CY - 210, 80)),
            contour(pen, bar(CX - 210, CY - 210, CX + 210, CY + 210, 80)),
        ),
    ),
    0x2193: (
        "uni2193",
        lambda pen: (
            contour(pen, [(CX - 40, CY + 290), (CX + 40, CY + 290), (CX + 40, CY - 60), (CX - 40, CY - 60)]),
            contour(pen, [(CX - 200, CY - 20), (CX + 200, CY - 20), (CX, CY - 290)]),
        ),
    ),
    0x2315: ("uni2315", search),
}


def build(path):
    order = [".notdef"] + [name for name, _ in GLYPHS.values()]
    fb = FontBuilder(UPM, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({code: name for code, (name, _) in GLYPHS.items()})
    glyphs = {".notdef": glyph(notdef)}
    glyphs.update({name: glyph(draw) for name, draw in GLYPHS.values()})
    fb.setupGlyf(glyphs)
    metrics = {}
    for name in order:
        g = fb.font["glyf"][name]
        g.recalcBounds(fb.font["glyf"])
        metrics[name] = (ADVANCE if name != ".notdef" else 700, getattr(g, "xMin", 0))
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=1000, descent=-265)
    fb.setupNameTable(
        {
            "copyright": "Synthetic glyphs authored for macon-ui (MIT OR Apache-2.0); no upstream font data",
            "familyName": "Macon Gallery Symbols",
            "styleName": "Regular",
            "uniqueFontIdentifier": "MaconGallerySymbols-Regular-1.000",
            "fullName": "Macon Gallery Symbols Regular",
            "psName": "MaconGallerySymbols-Regular",
            "version": "Version 1.000",
        }
    )
    fb.setupOS2(
        sTypoAscender=1000,
        sTypoDescender=-265,
        sTypoLineGap=0,
        usWinAscent=1261,
        usWinDescent=265,
        sxHeight=530,
        sCapHeight=740,
        achVendID="NONE",
    )
    fb.setupPost()
    head = fb.font["head"]
    head.created = head.modified = FIXED_TIME
    fb.font.recalcTimestamp = False
    fb.save(path)


if __name__ == "__main__":
    build(sys.argv[1] if len(sys.argv) > 1 else "MaconGallerySymbols.ttf")
