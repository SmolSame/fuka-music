#!/usr/bin/env python3
"""Turns the app's Lucide icons and its own mark into Android vector drawables.

Run it after changing `ICONS` or `assets/icon.svg`. The drawables are committed, so a build does not
need it.
"""

import re
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACK = ROOT / "assets" / "icons" / "lucide"
OUT = ROOT / "android" / "app" / "src" / "main" / "res" / "drawable"
NS = "{http://www.w3.org/2000/svg}"

ICONS = [
    "house", "search", "library-big", "heart", "heart-filled", "ellipsis", "play-filled",
    "pause-filled", "skip-back", "skip-forward", "shuffle", "repeat", "repeat-one", "list-music",
    "mic-vocal", "settings", "chevron-down", "chevron-left", "chevron-right", "x", "plus",
    "list-start", "list-end", "list-plus", "disc-3", "user-round", "music", "trash-2",
    "grip-vertical", "wifi-off", "log-out", "external-link", "send", "check", "download",
    "circle-arrow-down", "moon", "clock", "smartphone", "pencil", "file-music",
]


def number(value):
    return f"{float(value):g}"


def ellipse(cx, cy, rx, ry):
    cx, cy, rx, ry = map(float, (cx, cy, rx, ry))
    return (
        f"M{cx - rx:g} {cy:g}a{rx:g} {ry:g} 0 1 0 {2 * rx:g} 0"
        f"a{rx:g} {ry:g} 0 1 0 {-2 * rx:g} 0z"
    )


def rounded(x, y, w, h, r):
    x, y, w, h, r = map(float, (x, y, w, h, r))
    r = min(r, w / 2, h / 2)
    if not r:
        return f"M{x:g} {y:g}h{w:g}v{h:g}h{-w:g}z"
    return (
        f"M{x + r:g} {y:g}h{w - 2 * r:g}a{r:g} {r:g} 0 0 1 {r:g} {r:g}v{h - 2 * r:g}"
        f"a{r:g} {r:g} 0 0 1 {-r:g} {r:g}h{2 * r - w:g}a{r:g} {r:g} 0 0 1 {-r:g} {-r:g}"
        f"v{2 * r - h:g}a{r:g} {r:g} 0 0 1 {r:g} {-r:g}z"
    )


def outline(shape):
    """The path data of any shape the icons use."""
    kind = shape.tag.removeprefix(NS)
    get = lambda key, default="0": shape.get(key, default)
    if kind == "path":
        return get("d")
    if kind == "circle":
        return ellipse(get("cx"), get("cy"), get("r"), get("r"))
    if kind == "ellipse":
        return ellipse(get("cx"), get("cy"), get("rx"), get("ry"))
    if kind == "line":
        return f"M{number(get('x1'))} {number(get('y1'))}L{number(get('x2'))} {number(get('y2'))}"
    if kind == "rect":
        return rounded(get("x"), get("y"), get("width"), get("height"), get("rx", get("ry")))
    if kind in ("polyline", "polygon"):
        points = re.findall(r"-?[\d.]+", get("points"))
        pairs = [" ".join(points[i : i + 2]) for i in range(0, len(points), 2)]
        return "M" + "L".join(pairs) + ("z" if kind == "polygon" else "")
    raise SystemExit(f"unknown shape {kind}")


def drawable(name):
    svg = ET.parse(PACK / f"{name}.svg").getroot()
    paths = []
    for shape in svg.iter():
        if shape is svg or shape.tag == NS + "g":
            continue
        fill = shape.get("fill", svg.get("fill", "none"))
        stroke = shape.get("stroke", svg.get("stroke", "none"))
        lines = [f'        android:pathData="{outline(shape)}"']
        if fill != "none":
            lines.append('        android:fillColor="#FF000000"')
        if stroke != "none":
            lines += [
                '        android:strokeColor="#FF000000"',
                f'        android:strokeWidth="{svg.get("stroke-width", "2")}"',
                '        android:strokeLineCap="round"',
                '        android:strokeLineJoin="round"',
            ]
        paths.append("    <path\n" + "\n".join(lines) + " />")
    _, _, width, height = svg.get("viewBox").split()
    write(f"ic_{name.replace('-', '_')}", 24, width, height, "\n".join(paths))


def write(name, size, width, height, body):
    (OUT / f"{name}.xml").write_text(
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        f'    android:width="{size}dp"\n    android:height="{size}dp"\n'
        f'    android:viewportWidth="{width}"\n    android:viewportHeight="{height}">\n'
        f"{body}\n</vector>\n",
        encoding="utf-8",
    )


def mark():
    """The wave with the fin: the launcher icon's two palettes, and the one-colour status icon."""
    svg = ET.parse(ROOT / "assets" / "icon.svg").getroot()
    shapes = [outline(shape) for shape in svg.find(f"{NS}g")]
    # an adaptive icon shows the middle 72 of 108 units, and launchers crop it to a circle
    scale = 108 * (72 / 108) / 256
    shift = (108 - 256 * scale) / 2

    def glyph(paint):
        return "\n".join(
            f'        <path android:pathData="{data}" android:fillColor="{paint}" />'
            for data in shapes
        )

    def launcher(name, paint):
        write(
            name, 108, 108, 108,
            f'    <group android:scaleX="{scale:g}" android:scaleY="{scale:g}"'
            f' android:translateX="{shift:g}" android:translateY="{shift:g}">\n'
            f"{glyph(paint)}\n    </group>",
        )

    launcher("launcher_wave", "@color/launcher_wave")
    launcher("launcher_mono", "#FF000000")
    launcher("widget_wave", "@color/widget_ink")
    write(
        "ic_fuka", 24, 176, 176,
        '    <group android:translateX="-40" android:translateY="-40">\n'
        f'{glyph("#FF000000")}\n    </group>',
    )


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for icon in ICONS:
        drawable(icon)
    mark()
    print(f"icons: {len(ICONS)} drawables and the mark")
