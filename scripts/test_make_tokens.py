"""Tests of the generator of the shared design tokens (`make-tokens.py`)."""

import importlib.util
import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "make-tokens.py"

_spec = importlib.util.spec_from_file_location("make_tokens", SCRIPT)
make_tokens = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(make_tokens)

TOKENS = json.loads((ROOT / "design" / "tokens.json").read_text(encoding="utf-8"))

ROLES = (
    "ground",
    "surface",
    "tile",
    "tile-border",
    "text",
    "muted",
    "line",
    "accent",
    "on-accent",
    "selected",
    "danger",
)


def css_block(css: str, theme: str) -> str:
    """The declarations of the rule whose selector names `theme`."""
    match = re.search(r'[^{}]*\[data-zg-theme="%s"\][^{}]*\{([^}]*)\}' % theme, css)
    if match is None:
        raise AssertionError(f"no rule for the theme {theme}")
    return match.group(1)


class RenderTest(unittest.TestCase):
    def test_css_has_every_role_in_every_theme(self):
        css = make_tokens.render_css(TOKENS)
        for theme in ("light", "oled", "base"):
            block = css_block(css, theme)
            for role in ROLES:
                self.assertIn(f"--zg-{role}:", block, f"{theme}/{role}")

    def test_light_is_the_default_theme(self):
        css = make_tokens.render_css(TOKENS)
        self.assertRegex(css, r':root,\s*\[data-zg-theme="light"\]\s*\{')

    def test_css_has_the_shapes(self):
        css = make_tokens.render_css(TOKENS)
        for line in (
            "--zg-radius-tile: 12px;",
            "--zg-radius-group: 14px;",
            "--zg-radius-sheet: 20px;",
            "--zg-space-1: 4px;",
            "--zg-space-4: 16px;",
            "--zg-font-label: 11px;",
            "--zg-font-body: 14px;",
            "--zg-font-title: 20px;",
        ):
            self.assertIn(line, css)

    def test_oled_surfaces_are_pure_black(self):
        oled = TOKENS["themes"]["oled"]
        self.assertEqual((oled["ground"], oled["surface"], oled["tile"]), ("#000000",) * 3)

    def test_text_contrast(self):
        for name, theme in TOKENS["themes"].items():
            for back in ("ground", "surface", "tile"):
                self.assertGreaterEqual(make_tokens.contrast(theme["text"], theme[back]), 7.0, name)
                self.assertGreaterEqual(make_tokens.contrast(theme["muted"], theme[back]), 4.5, name)
            self.assertGreaterEqual(make_tokens.contrast(theme["onAccent"], theme["accent"]), 4.5, name)

    def test_light_edges_are_seen(self):
        # The light look is read in the sun: edges and tiles must stand out from white.
        light = TOKENS["themes"]["light"]
        self.assertEqual(light["tileBorder"], light["line"])
        self.assertGreaterEqual(make_tokens.contrast(light["line"], light["surface"]), 2.5)
        self.assertGreaterEqual(make_tokens.contrast(light["line"], light["tile"]), 2.0)
        self.assertGreaterEqual(make_tokens.contrast(light["tile"], light["surface"]), 1.25)
        for back in ("ground", "surface", "tile", "selected"):
            self.assertGreaterEqual(make_tokens.contrast(light["accent"], light[back]), 4.5, back)

    def test_contrast_of_black_on_white(self):
        self.assertAlmostEqual(make_tokens.contrast("#000000", "#ffffff"), 21.0, places=1)

    def test_swift_names_match_css_roles(self):
        swift = make_tokens.render_swift(TOKENS)
        for name in (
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
        ):
            self.assertIn(f"static let {name}", swift)
        for name in ("tile", "group", "sheet"):
            self.assertRegex(swift, rf"static let {name}: CGFloat = \d+")
        self.assertIn("static let s4: CGFloat = 16", swift)

    def test_swift_dark_is_the_oled_theme(self):
        swift = make_tokens.render_swift(TOKENS)
        oled = TOKENS["themes"]["oled"]["accent"].lstrip("#").upper()
        light = TOKENS["themes"]["light"]["accent"].lstrip("#").upper()
        self.assertRegex(swift, rf"static let accent = dynamic\(light: 0x{light}(FF)?, dark: 0x{oled}(FF)?\)")


class KotlinTest(unittest.TestCase):
    def test_kotlin_has_every_role_in_both_themes(self):
        kotlin = make_tokens.render_kotlin(TOKENS)
        for name, theme in (("light", "light"), ("dark", "oled")):
            block = re.search(rf"val {name} = ZGColors\((.*?)\n    \)", kotlin, re.S)
            self.assertIsNotNone(block, name)
            for role in make_tokens.ROLES:
                value = TOKENS["themes"][theme][role]
                expected = (
                    "Color(0x00000000)"
                    if value == "transparent"
                    else f"Color(0xFF{value.lstrip('#').upper()})"
                )
                self.assertIn(f"{role} = {expected}", block.group(1), f"{name}/{role}")
        for group, scope in (("radius", "Radius"), ("space", "Space"), ("font", "FontSize")):
            for key, value in TOKENS[group].items():
                prefix = "s" if group == "space" else ""
                self.assertIn(f"val {prefix}{key} = {value}.dp" if group != "font" else f"val {key} = {value}.sp", kotlin)

    def test_kotlin_says_it_is_generated(self):
        self.assertIn("generated from design/tokens.json", make_tokens.render_kotlin(TOKENS).splitlines()[0])

    def test_kotlin_is_an_output(self):
        outputs = make_tokens.outputs(TOKENS)
        path = "apps/trail-android/app/src/main/kotlin/de/zeibig/zerogrid/trail/design/Tokens.kt"
        self.assertEqual(outputs[path], make_tokens.render_kotlin(TOKENS))


class CheckTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)

    def run_script(self, *arguments):
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--out-root", str(self.root), *arguments],
            capture_output=True,
            text=True,
            check=False,
        )

    def test_check_accepts_fresh_outputs(self):
        self.assertEqual(self.run_script().returncode, 0)
        self.assertEqual(self.run_script("--check").returncode, 0)

    def test_check_reports_a_stale_output(self):
        self.assertEqual(self.run_script().returncode, 0)
        stale = self.root / "apps" / "sky" / "ui" / "design" / "tokens.css"
        stale.write_text(stale.read_text(encoding="utf-8") + " ", encoding="utf-8")
        result = self.run_script("--check")
        self.assertEqual(result.returncode, 1)
        self.assertIn("apps/sky/ui/design/tokens.css", result.stdout + result.stderr)

    def test_check_reports_a_missing_output(self):
        result = self.run_script("--check")
        self.assertEqual(result.returncode, 1)

    def test_the_checked_in_outputs_are_fresh(self):
        result = subprocess.run(
            [sys.executable, str(SCRIPT), "--check"], capture_output=True, text=True, check=False
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


class ComponentsTest(unittest.TestCase):
    SOURCE = ROOT / "design" / "components.css"

    def test_components_use_only_tokens(self):
        css = self.SOURCE.read_text(encoding="utf-8")
        self.assertIsNone(re.search(r"#[0-9a-fA-F]{3,8}\b", css), "a colour outside the tokens")
        self.assertNotIn("rgb(", css)

    def test_components_have_the_classes(self):
        css = self.SOURCE.read_text(encoding="utf-8")
        for name in (
            ".zg-group",
            ".zg-group-title",
            ".zg-row",
            ".zg-row-icon",
            ".zg-row-text",
            ".zg-row-title",
            ".zg-row-value",
            ".zg-card",
            ".zg-card-title",
            ".zg-card-text",
            ".zg-status",
            ".zg-card-actions",
            ".zg-btn",
            ".zg-back",
            ".zg-tile",
            ".zg-tile-label",
            ".zg-tile-value",
            ".zg-tile-unit",
        ):
            self.assertRegex(css, re.escape(name) + r"[\s,.:{\[]", name)
        for state in ("on", "partial", "off", "error"):
            self.assertIn(f'[data-state="{state}"]', css)

    def test_components_are_copied_and_checked(self):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)

        def run(*arguments):
            return subprocess.run(
                [sys.executable, str(SCRIPT), "--out-root", str(root), *arguments],
                capture_output=True,
                text=True,
                check=False,
            )

        self.assertEqual(run().returncode, 0)
        source = self.SOURCE.read_text(encoding="utf-8")
        for app in ("apps/base/ui/src/design", "apps/sky/ui/design"):
            copy = (root / app / "components.css").read_text(encoding="utf-8")
            notice, _, rest = copy.partition("\n")
            self.assertIn("generated from design/components.css", notice)
            self.assertEqual(rest, source)
        changed = root / "apps/base/ui/src/design/components.css"
        changed.write_text(changed.read_text(encoding="utf-8") + "x", encoding="utf-8")
        result = run("--check")
        self.assertEqual(result.returncode, 1)
        self.assertIn("apps/base/ui/src/design/components.css", result.stderr)


ICON_NAMES = (
    "account", "connections", "server", "base", "map", "tour", "route", "flight",
    "photo", "voice", "text", "settings", "speech", "advanced", "about", "build",
    "airspace", "vario", "warning", "takeoff", "thermal", "sensors", "more", "stats",
    "gear", "messages", "pin", "plus", "file",
)  # fmt: skip
ICON_FILES = ("apps/base/ui/src/design/icons.ts", "apps/sky/ui/design/icons.js")


class IconsTest(unittest.TestCase):
    SOURCE = ROOT / "design" / "icons.json"

    def test_outputs_have_both_icon_files_with_every_name(self):
        outputs = make_tokens.outputs(TOKENS)
        for path in ICON_FILES:
            self.assertIn(path, outputs)
            self.assertIn("generated from design/icons.json", outputs[path].splitlines()[0])
            for name in ICON_NAMES:
                self.assertRegex(outputs[path], rf"\b{name}\b", f"{path}/{name}")

    def test_the_source_has_exactly_these_names(self):
        icons = json.loads(self.SOURCE.read_text(encoding="utf-8"))
        self.assertEqual(sorted(icons), sorted(ICON_NAMES))

    def test_icons_are_plain_shapes(self):
        import xml.etree.ElementTree as ET

        icons = json.loads(self.SOURCE.read_text(encoding="utf-8"))
        for name, body in icons.items():
            self.assertNotIn("<script", body, name)
            self.assertNotIn("<svg", body, name)
            root = ET.fromstring(f"<g>{body}</g>")
            for element in root.iter():
                self.assertIn(element.tag, ("g", "path", "circle", "rect", "line"), name)

    def test_icon_files_are_valid_for_their_language(self):
        outputs = make_tokens.outputs(TOKENS)
        ts = outputs[ICON_FILES[0]]
        self.assertIn("export type ZgIcon", ts)
        self.assertIn("export const ZG_ICONS: Record<ZgIcon, string>", ts)
        js = outputs[ICON_FILES[1]]
        self.assertIn("const ZgIcons", js)
        self.assertNotIn("export ", js)


if __name__ == "__main__":
    unittest.main()
