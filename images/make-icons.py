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


ZEST_ORANGE = "#f48d11"
ZEST_LIME = "#96dc2e"
VOLUME_STATES = ("muted", "low", "medium", "high")


def wave(radius: float, cx: float = 30.0, cy: float = 32.0) -> str:
    dx = radius * 0.7071
    return (
        f'  <path d="M{cx + dx:.2f} {cy - dx:.2f} A{radius} {radius} 0 0 1 {cx + dx:.2f} {cy + dx:.2f}" '
        f'fill="none" stroke="{ZEST_LIME}" stroke-width="5.5" stroke-linecap="round"/>\n'
    )


def volume_svg(state: str) -> str:
    body = (
        f'  <path d="M7 24 H17 L30 12 V52 L17 40 H7 Z" fill="{ZEST_ORANGE}" '
        f'stroke="{ZEST_ORANGE}" stroke-width="4" stroke-linejoin="round"/>\n'
    )
    if state == "muted":
        marks = (
            f'  <path d="M41 23 L57 41 M57 23 L41 41" fill="none" stroke="{ZEST_ORANGE}" '
            f'stroke-width="5.5" stroke-linecap="round"/>\n'
        )
    else:
        count = VOLUME_STATES.index(state)
        marks = "".join(wave(r) for r in (10.0, 19.0, 28.0)[:count])
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">\n'
        f"{body}{marks}"
        "</svg>\n"
    )


def make_volume_icons(tmp: Path) -> None:
    for state in VOLUME_STATES:
        svg = Path(tmp) / f"volume-{state}.svg"
        svg.write_text(volume_svg(state))
        render(svg, 256, ROOT / f"images/zestvol-{state}.png")
        for size in (22, 32, 64):
            png = Path(tmp) / f"volume-{state}-{size}.png"
            render(svg, size, png)
            write_argb(png, ROOT / f"images/zestvol-{state}-{size}.argb")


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
