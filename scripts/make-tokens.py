#!/usr/bin/env python3
"""Writes the design tokens of the three apps from `design/tokens.json`, and
copies the shared components (`design/components.css`) to Base and Sky and writes
the shared icon set (`design/icons.json`) for both.

    python3 scripts/make-tokens.py           write every output
    python3 scripts/make-tokens.py --check   exit 1 if an output is stale

Base and Sky get CSS variables, Trail gets Swift constants and Trail for Android Kotlin ones. The outputs are
checked in; never edit them by hand.
"""

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "design" / "tokens.json"
COMPONENTS = ROOT / "design" / "components.css"
ICONS = ROOT / "design" / "icons.json"
NOTICE = "generated from design/tokens.json by scripts/make-tokens.py – do not edit"

# The roles of a theme, in the order of the outputs.
ROLES = (
    "ground",
    "surface",
    "tile",
    "tileBorder",
    "text",
    "muted",
    "line",
    "accent",
    "onAccent",
    "selected",
    "danger",
)

# Light is what a page gets without a theme.
SELECTORS = {
    "light": ':root,\n[data-zg-theme="light"]',
    "oled": '[data-zg-theme="oled"]',
    "base": '[data-zg-theme="base"]',
}


def kebab(name: str) -> str:
    """`tileBorder` as `tile-border`."""
    return re.sub(r"(?<!^)(?=[A-Z])", "-", name).lower()


def channels(color: str) -> tuple[int, int, int]:
    value = color.lstrip("#")
    if len(value) != 6:
        raise ValueError(f"not a colour of the form #rrggbb: {color}")
    return int(value[0:2], 16), int(value[2:4], 16), int(value[4:6], 16)


def luminance(color: str) -> float:
    """The relative luminance of WCAG 2."""

    def linear(channel: int) -> float:
        part = channel / 255
        return part / 12.92 if part <= 0.03928 else ((part + 0.055) / 1.055) ** 2.4

    red, green, blue = (linear(channel) for channel in channels(color))
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def contrast(first: str, second: str) -> float:
    """The contrast ratio of WCAG 2 between two colours, 1 to 21."""
    lighter, darker = sorted((luminance(first), luminance(second)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


def render_css(tokens: dict) -> str:
    lines = [f"/* {NOTICE} */", ""]
    for theme, selector in SELECTORS.items():
        lines.append(f"{selector} {{")
        for role in ROLES:
            lines.append(f"  --zg-{kebab(role)}: {tokens['themes'][theme][role]};")
        if theme == "light":
            for group in ("radius", "space", "font"):
                for name, value in tokens[group].items():
                    lines.append(f"  --zg-{group}-{name}: {value}px;")
        lines.append("}")
        lines.append("")
    return "\n".join(lines)


def rgba(color: str) -> str:
    """`#7fd1a6` as `0x7FD1A6FF`; `transparent` has no alpha."""
    if color == "transparent":
        return "0x00000000"
    red, green, blue = channels(color)
    return f"0x{red:02X}{green:02X}{blue:02X}FF"


def render_swift(tokens: dict) -> str:
    light, dark = tokens["themes"]["light"], tokens["themes"]["oled"]
    lines = [
        f"// {NOTICE}",
        "",
        "import SwiftUI",
        "import UIKit",
        "",
        "/// The design tokens of ZeroGrid. Dark is the OLED theme: black surfaces.",
        "enum ZG {",
        "    enum Color {",
    ]
    for role in ROLES:
        lines.append(
            f"        static let {role} = dynamic(light: {rgba(light[role])}, dark: {rgba(dark[role])})"
        )
    lines += [
        "",
        "        private static func dynamic(light: UInt32, dark: UInt32) -> SwiftUI.Color {",
        "            SwiftUI.Color(UIColor { traits in",
        "                UIColor(zgRGBA: traits.userInterfaceStyle == .dark ? dark : light)",
        "            })",
        "        }",
        "    }",
        "",
        "    enum Radius {",
    ]
    for name, value in tokens["radius"].items():
        lines.append(f"        static let {name}: CGFloat = {value}")
    lines += ["    }", "", "    enum Space {"]
    for name, value in tokens["space"].items():
        lines.append(f"        static let s{name}: CGFloat = {value}")
    lines += ["    }", "", "    enum FontSize {"]
    for name, value in tokens["font"].items():
        lines.append(f"        static let {name}: CGFloat = {value}")
    lines += [
        "    }",
        "}",
        "",
        "private extension UIColor {",
        "    convenience init(zgRGBA value: UInt32) {",
        "        self.init(",
        "            red: CGFloat((value >> 24) & 0xFF) / 255,",
        "            green: CGFloat((value >> 16) & 0xFF) / 255,",
        "            blue: CGFloat((value >> 8) & 0xFF) / 255,",
        "            alpha: CGFloat(value & 0xFF) / 255)",
        "    }",
        "}",
        "",
    ]
    return "\n".join(lines)


def argb(color: str) -> str:
    """`#7fd1a6` as `Color(0xFF7FD1A6)`; `transparent` has no alpha."""
    if color == "transparent":
        return "Color(0x00000000)"
    red, green, blue = channels(color)
    return f"Color(0xFF{red:02X}{green:02X}{blue:02X})"


def render_kotlin(tokens: dict) -> str:
    """Trail for Android: both themes as values of `ZGColors`, the shapes as dp and sp."""
    lines = [
        f"// {NOTICE}",
        "",
        "package de.zeibig.zerogrid.trail.design",
        "",
        "import androidx.compose.runtime.Immutable",
        "import androidx.compose.ui.graphics.Color",
        "import androidx.compose.ui.unit.dp",
        "import androidx.compose.ui.unit.sp",
        "",
        "/** The colours of one theme. */",
        "@Immutable",
        "class ZGColors(",
    ]
    lines += [f"    val {role}: Color," for role in ROLES]
    lines += [")", "", "/** The design tokens of ZeroGrid. Dark is the OLED theme: black surfaces. */", "object ZG {"]
    for name, theme in (("light", "light"), ("dark", "oled")):
        lines.append(f"    val {name} = ZGColors(")
        lines += [f"        {role} = {argb(tokens['themes'][theme][role])}," for role in ROLES]
        lines += ["    )", ""]
    lines.append("    object Radius {")
    lines += [f"        val {name} = {value}.dp" for name, value in tokens["radius"].items()]
    lines += ["    }", "", "    object Space {"]
    lines += [f"        val s{name} = {value}.dp" for name, value in tokens["space"].items()]
    lines += ["    }", "", "    object FontSize {"]
    lines += [f"        val {name} = {value}.sp" for name, value in tokens["font"].items()]
    lines += ["    }", "}", ""]
    return "\n".join(lines)


def render_components() -> str:
    """The shared components as they are, under a notice."""
    source = COMPONENTS.read_text(encoding="utf-8")
    return f"/* generated from design/components.css by scripts/make-tokens.py – do not edit */\n{source}"


def render_icons_ts(icons: dict[str, str]) -> str:
    """The icon set for Base: bodies of a 24 × 24 box, drawn by `icon()` in `icons.ts`."""
    names = " | ".join(json.dumps(name) for name in icons)
    lines = [
        "// generated from design/icons.json by scripts/make-tokens.py – do not edit",
        "",
        f"export type ZgIcon = {names};",
        "",
        "/** The inner markup of each icon for viewBox 0 0 24 24, stroke 2 (Lucide, ISC licence). */",
        "export const ZG_ICONS: Record<ZgIcon, string> = {",
    ]
    for name, body in icons.items():
        lines.append(f"  {name}: {json.dumps(body, ensure_ascii=False)},")
    lines += ["};", ""]
    return "\n".join(lines)


def render_icons_js(icons: dict[str, str]) -> str:
    """The icon set for Sky, a plain script (no modules) that defines `ZgIcons`."""
    lines = [
        "// generated from design/icons.json by scripts/make-tokens.py – do not edit",
        "",
        '"use strict";',
        "",
        "const ZgIcons = (() => {",
        "  const bodies = {",
    ]
    for name, body in icons.items():
        lines.append(f"    {name}: {json.dumps(body, ensure_ascii=False)},")
    lines += [
        "  };",
        "  return {",
        "    names: Object.keys(bodies),",
        "    /** The icon as an SVG string; it takes its colour from the text colour. */",
        "    svg(name, size = 20) {",
        "      return (",
        '        `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 24 24" ` +',
        '        `fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" ` +',
        '        `stroke-linejoin="round" aria-hidden="true">${bodies[name]}</svg>`',
        "      );",
        "    },",
        "  };",
        "})();",
        "",
    ]
    return "\n".join(lines)


def outputs(tokens: dict) -> dict[str, str]:
    """Every output by its path below the root of the repository."""
    css = render_css(tokens)
    components = render_components()
    icons = json.loads(ICONS.read_text(encoding="utf-8"))
    return {
        "apps/base/ui/src/design/tokens.css": css,
        "apps/base/ui/src/design/components.css": components,
        "apps/sky/ui/design/tokens.css": css,
        "apps/sky/ui/design/components.css": components,
        "apps/base/ui/src/design/icons.ts": render_icons_ts(icons),
        "apps/sky/ui/design/icons.js": render_icons_js(icons),
        "apps/trail/ZeroGridTrail/Design/Tokens.swift": render_swift(tokens),
        "apps/trail-android/app/src/main/kotlin/de/zeibig/zerogrid/trail/design/Tokens.kt": render_kotlin(tokens),
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="only compare, write nothing")
    parser.add_argument("--out-root", type=Path, default=ROOT, help="where the outputs go (tests)")
    arguments = parser.parse_args(argv)

    tokens = json.loads(SOURCE.read_text(encoding="utf-8"))
    stale = []
    for relative, content in outputs(tokens).items():
        path = arguments.out_root / relative
        if arguments.check:
            if not path.is_file() or path.read_text(encoding="utf-8") != content:
                stale.append(relative)
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
    for relative in stale:
        print(f"stale: {relative} – run python3 scripts/make-tokens.py", file=sys.stderr)
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
