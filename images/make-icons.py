#!/usr/bin/env python3

import re
import subprocess
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
PANEL_DARK = "#1a1d23"
MARK_SVG = ROOT / "images/logo/zestbay-mark.svg"


def square_svg(pad: float, background: str = "") -> str:
    mark = MARK_SVG.read_text()
    vb = re.search(r'viewBox="([^"]+)"', mark).group(1)
    body = mark[mark.index(">", mark.index("<svg")) + 1:mark.rindex("</svg>")]
    p = 64 * pad
    bg = f'  <rect width="64" height="64" rx="{64 * 0.22:.2f}" fill="{background}"/>\n' if background else ""
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">\n'
        f"{bg}"
        f'  <svg x="{p:.2f}" y="{p:.2f}" width="{64 - 2 * p:.2f}" height="{64 - 2 * p:.2f}" '
        f'viewBox="{vb}" preserveAspectRatio="xMidYMid meet">{body}</svg>\n'
        "</svg>\n"
    )


def render(svg: Path, size: int, out: Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size), "-o", str(out), str(svg)],
        check=True,
    )


def write_argb(png: Path, out: Path) -> None:
    rgba = Image.open(png).convert("RGBA").tobytes()
    data = bytearray(len(rgba))
    data[0::4] = rgba[3::4]
    data[1::4] = rgba[0::4]
    data[2::4] = rgba[1::4]
    data[3::4] = rgba[2::4]
    out.write_bytes(bytes(data))


VOLUME_DIR = ROOT / "images/volume"
VOLUME_SIZES = (22, 32, 64)
STROKE = 'fill="none" stroke="#fff" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"'
LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
LETTER_FONT = "DejaVu Sans"


def stroke(d: str, w: float = 4.5) -> str:
    return f'<path d="{d}" {STROKE.format(w=w)}/>'


def solid(d: str) -> str:
    return f'<path d="{d}" fill="#fff"/>'


def rrect(x: float, y: float, w: float, h: float, r: float) -> str:
    return (
        f"M{x + r} {y} H{x + w - r} A{r} {r} 0 0 1 {x + w} {y + r} V{y + h - r} "
        f"A{r} {r} 0 0 1 {x + w - r} {y + h} H{x + r} A{r} {r} 0 0 1 {x} {y + h - r} "
        f"V{y + r} A{r} {r} 0 0 1 {x + r} {y} Z"
    )


def wave_path(radius: float, cx: float = 30.0, cy: float = 32.0) -> str:
    dx = radius * 0.7071
    return f"M{cx + dx:.2f} {cy - dx:.2f} A{radius} {radius} 0 0 1 {cx + dx:.2f} {cy + dx:.2f}"


SPEAKER_BODY = '<path d="M7 24 H17 L30 12 V52 L17 40 H7 Z" fill="#fff" stroke="#fff" stroke-width="4" stroke-linejoin="round"/>'
SLASH = "M9 9 L55 55"

HEADPHONE_CUPS = (rrect(5, 33, 18, 25, 5), rrect(41, 33, 18, 25, 5))
HEADPHONE_BAND = stroke("M9 35 V32 A23 23 0 0 1 55 32 V35")
MONITOR_BOX = rrect(13, 4, 38, 56, 6)
MIC_CAPSULE = rrect(22, 4, 20, 36, 10)
STUDIO_CAPSULE = rrect(17, 4, 30, 40, 15)

STYLES = {
    "speaker": {
        "base": SPEAKER_BODY,
        "muted": SPEAKER_BODY + stroke("M41 23 L57 41 M57 23 L41 41", 5.5),
        "waves": [(stroke(wave_path(r), 5.5), t) for r, t in ((10.0, 1), (19.0, 87), (28.0, 171))],
    },
    "headphones": {
        "base": HEADPHONE_BAND + "".join(stroke(c) for c in HEADPHONE_CUPS),
        "fill": "".join(solid(c) for c in HEADPHONE_CUPS),
        "span": (33, 58),
    },
    "monitor": {
        "base": stroke(MONITOR_BOX)
        + '<circle cx="32" cy="41" r="11" fill="none" stroke="#fff" stroke-width="4"/>'
        + '<circle cx="32" cy="17" r="5" fill="none" stroke="#fff" stroke-width="3.5"/>',
        "fill": solid(MONITOR_BOX),
        "span": (4, 60),
    },
    "microphone": {
        "base": stroke(MIC_CAPSULE) + stroke("M13 30 A19 19 0 0 0 51 30") + stroke("M32 49 V58 M22 59 H42"),
        "fill": solid(MIC_CAPSULE),
        "span": (4, 40),
    },
    "studio-mic": {
        "base": stroke(STUDIO_CAPSULE)
        + stroke("M21 16 H43 M18 24 H46 M18 32 H46", 3)
        + stroke("M27 45 V50 H37 V45 M32 50 V58 M21 59 H43"),
        "fill": solid(STUDIO_CAPSULE),
        "span": (4, 44),
    },
    "headset": {
        "base": stroke("M9 35 V32 A23 23 0 0 1 55 32 V35")
        + "".join(stroke(c) for c in (rrect(5, 30, 17, 22, 5), rrect(42, 30, 17, 22, 5)))
        + stroke("M13 52 Q13 60 26 60", 4)
        + '<circle cx="30" cy="60" r="3.5" fill="#fff"/>',
        "fill": "".join(solid(c) for c in (rrect(5, 30, 17, 22, 5), rrect(42, 30, 17, 22, 5))),
        "span": (30, 52),
    },
}


def svg_doc(body: str, size: int = 64, defs: str = "") -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}">'
        f"{defs}{body}</svg>\n"
    )


def muted_with_slash(base: str) -> str:
    defs = (
        '<defs><mask id="knock" maskUnits="userSpaceOnUse" x="0" y="0" width="64" height="64">'
        '<rect width="64" height="64" fill="#fff"/>'
        f'<path d="{SLASH}" fill="none" stroke="#000" stroke-width="12" stroke-linecap="round"/>'
        "</mask></defs>"
    )
    return defs + f'<g mask="url(#knock)">{base}</g>' + stroke(SLASH, 5)


def alpha(body: str, size: int, tmp: Path, name: str) -> list[int]:
    svg = tmp / f"{name}-{size}.svg"
    svg.write_text(svg_doc(body))
    png = tmp / f"{name}-{size}.png"
    render(svg, size, png)
    return list(Image.open(png).convert("RGBA").getchannel("A").tobytes())


def write_style(name: str, spec: dict, tmp: Path) -> None:
    for size in VOLUME_SIZES:
        base = alpha(spec["base"], size, tmp, f"{name}-base")
        muted_body = spec.get("muted") or muted_with_slash(spec["base"])
        muted = alpha(muted_body, size, tmp, f"{name}-muted")
        level = [0] * (size * size)
        threshold = [0] * (size * size)
        if "waves" in spec:
            for i, (body, t) in enumerate(spec["waves"]):
                wave = alpha(body, size, tmp, f"{name}-wave{i}")
                for px, a in enumerate(wave):
                    if a > level[px]:
                        level[px] = a
                        threshold[px] = t
        else:
            fill = alpha(spec["fill"], size, tmp, f"{name}-fill")
            top, bottom = spec["span"]
            scale = 64 / size
            for px, a in enumerate(fill):
                if not a:
                    continue
                y = (px // size + 0.5) * scale
                t = min(max((bottom - y) / (bottom - top), 0.0), 1.0)
                level[px] = a
                threshold[px] = round(t * 255)
        data = bytearray(size * size * 4)
        data[0::4] = bytes(base)
        data[1::4] = bytes(muted)
        data[2::4] = bytes(level)
        data[3::4] = bytes(threshold)
        (VOLUME_DIR / f"{name}-{size}.layers").write_bytes(bytes(data))


def badge_box(size: int) -> tuple[int, int]:
    side = int(size * 0.5 + 0.5)
    margin = max(1, int(size / 32 + 0.5))
    return size - margin - side, side


def write_badges(tmp: Path) -> None:
    for size in VOLUME_SIZES:
        x0, side = badge_box(size)
        radius = side * 0.24
        gap = max(1.0, size / 22)
        shape = f'<path d="{rrect(x0, x0, side, side, radius)}" fill="#fff"/>'
        ring = f'<path d="{rrect(x0 - gap, x0 - gap, side + 2 * gap, side + 2 * gap, radius + gap)}" fill="#fff"/>'
        layers = []
        for name, body in (("badge", shape), ("badge-ring", ring)):
            svg = tmp / f"{name}-{size}.svg"
            svg.write_text(svg_doc(body, size))
            png = tmp / f"{name}-{size}.png"
            render(svg, size, png)
            layers.append(bytes(Image.open(png).convert("RGBA").getchannel("A").tobytes()))
        data = bytearray(size * size * 2)
        data[0::2] = layers[0]
        data[1::2] = layers[1]
        (VOLUME_DIR / f"badge-{size}.mask").write_bytes(bytes([x0, side]) + bytes(data))


def letter_mask(ch: str, side: int, tmp: Path) -> bytes:
    big = 256
    svg = tmp / f"letter-{ch}.svg"
    svg.write_text(
        svg_doc(
            f'<text x="128" y="200" font-family="{LETTER_FONT}" font-weight="bold" '
            f'font-size="200" text-anchor="middle" fill="#fff">{ch}</text>',
            big,
        )
    )
    png = tmp / f"letter-{ch}.png"
    render(svg, big, png)
    glyph = Image.open(png).convert("RGBA").getchannel("A")
    glyph = glyph.crop(glyph.getbbox())
    cap = side * 0.64
    w, h = glyph.size
    scale = cap / h
    if w * scale > side * 0.72:
        scale = side * 0.72 / w
    gw, gh = max(1, round(w * scale)), max(1, round(h * scale))
    glyph = glyph.resize((gw, gh), Image.LANCZOS)
    cell = Image.new("L", (side, side), 0)
    cell.paste(glyph, ((side - gw) // 2, (side - gh + 1) // 2))
    return cell.tobytes()


def write_letters(tmp: Path) -> None:
    for size in VOLUME_SIZES:
        _, side = badge_box(size)
        data = b"".join(letter_mask(ch, side, tmp) for ch in LETTERS)
        (VOLUME_DIR / f"letters-{size}.mask").write_bytes(data)


def make_volume_icons(tmp: Path) -> None:
    VOLUME_DIR.mkdir(parents=True, exist_ok=True)
    for name, spec in STYLES.items():
        write_style(name, spec, tmp)
    write_badges(tmp)
    write_letters(tmp)


def main() -> None:
    logo = ROOT / "images/logo"
    launcher = logo / "zestbay-launcher.svg"
    launcher.write_text(square_svg(0.08, PANEL_DARK))
    stale = logo / "zestbay-mark-light.svg"
    if stale.exists():
        stale.unlink()

    with tempfile.TemporaryDirectory() as tmp:
        tray = Path(tmp) / "tray.svg"
        tray.write_text(square_svg(0.02))
        render(launcher, 256, ROOT / "images/zesticon.png")
        render(tray, 256, ROOT / "images/zesttray.png")
        for size in (22, 32, 64):
            png = Path(tmp) / f"tray{size}.png"
            render(tray, size, png)
            write_argb(png, ROOT / f"images/zesttray-{size}.argb")
        make_volume_icons(Path(tmp))


if __name__ == "__main__":
    main()
