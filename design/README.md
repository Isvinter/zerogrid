# Design tokens and shared components

`tokens.json` is the one source of the colours, radii, spacings and font sizes of
ZeroGrid Base, Sky and Trail. `scripts/make-tokens.py` writes from it:

- `apps/base/ui/src/design/tokens.css` and `apps/sky/ui/design/tokens.css` (CSS variables `--zg-*`)
- `apps/trail/ZeroGridTrail/Design/Tokens.swift` (`ZG.Color`, `ZG.Radius`, `ZG.Space`)

Themes: `base` (the dark fir green of Base), `oled` (dark on the iPhone: pure black
surfaces with a thin edge), `light`. A page picks one with `data-zg-theme` on `<html>`.

Change a value here, run `python3 scripts/make-tokens.py`, and commit the outputs with
it. Never edit the outputs by hand: `python3 scripts/make-tokens.py --check` (also in
the CI) fails when they do not match. `python3 -m unittest scripts/test_make_tokens.py`
checks the contrasts.
