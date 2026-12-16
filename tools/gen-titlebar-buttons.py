#!/usr/bin/env python3
"""Generate original Luna-style title-bar button SVGs for the labwc theme.

These are drawn from scratch (no Microsoft artwork), so they can be committed.
Usage: tools/gen-titlebar-buttons.py [OUTPUT_DIR]
Default output: themes/labwc/Luna-Blue/labwc
"""

import pathlib
import sys

SIZE = 21

# (top-left highlight, bottom-right shade) per state
BLUE = {"normal": ("#5A8CFF", "#1A47D6"), "hover": ("#7FA8FF", "#2E5CE8")}
RED = {"normal": ("#E8866A", "#C2401C"), "hover": ("#F5A285", "#D85530")}
INACTIVE_OPACITY = 0.55

GLYPHS = {
    # Thick white underscore, bottom-left
    "iconify": '<rect x="5" y="13" width="7" height="3" fill="#fff"/>',
    # Window outline with a thick top edge
    "max": (
        '<rect x="5" y="5" width="11" height="11" fill="none" stroke="#fff" stroke-width="1"/>'
        '<rect x="5" y="5" width="11" height="3" fill="#fff"/>'
    ),
    # Two overlapping windows (Restore)
    "max_toggled": (
        '<rect x="8" y="4" width="9" height="8" fill="none" stroke="#fff" stroke-width="1"/>'
        '<rect x="8" y="4" width="9" height="2" fill="#fff"/>'
        '<rect x="4.5" y="8.5" width="9" height="8" fill="#3A68E4" stroke="#fff" stroke-width="1"/>'
        '<rect x="4.5" y="8.5" width="9" height="2" fill="#fff"/>'
    ),
    "close": (
        '<path d="M6 6 L15 15 M15 6 L6 15" stroke="#fff" stroke-width="2.4" '
        'stroke-linecap="square"/>'
    ),
}


def button_svg(glyph: str, colors: tuple[str, str], opacity: float) -> str:
    light, dark = colors
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}">
  <defs>
    <radialGradient id="face" cx="0.25" cy="0.2" r="1.1">
      <stop offset="0" stop-color="{light}"/>
      <stop offset="1" stop-color="{dark}"/>
    </radialGradient>
  </defs>
  <g opacity="{opacity}">
    <rect x="0.5" y="0.5" width="{SIZE - 1}" height="{SIZE - 1}" rx="3" fill="url(#face)" stroke="#fff" stroke-width="1"/>
    {GLYPHS[glyph]}
  </g>
</svg>
"""


def main() -> None:
    root = pathlib.Path(__file__).resolve().parent.parent
    out = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else root / "themes/labwc/Luna-Blue/labwc"
    out.mkdir(parents=True, exist_ok=True)
    for glyph in GLYPHS:
        palette = RED if glyph == "close" else BLUE
        for state, suffix in (("normal", ""), ("hover", "_hover")):
            for focus, opacity in (("active", 1.0), ("inactive", INACTIVE_OPACITY)):
                path = out / f"{glyph}{suffix}-{focus}.svg"
                path.write_text(button_svg(glyph, palette[state], opacity))
    print(f"wrote buttons to {out}")


if __name__ == "__main__":
    main()
