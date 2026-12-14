# Fonts of the `gallery_render` example

The gallery previews use only these fonts (never system fonts), so text shaping and rasterisation do not depend on
the machine that renders them.

| File | Source | Licence | Modified? |
|---|---|---|---|
| `BeVietnamPro-Regular.ttf` | Be Vietnam Pro 1.002 (The Be Vietnam Pro Project Authors, https://github.com/bettergui/BeVietnamPro); byte-identical copy of `crates/macon-engine/tests/fonts/BeVietnamPro-Regular.ttf` in macon-engine | SIL OFL 1.1 (`OFL.txt`) | No |
| `MaconGallerySymbols.ttf` | Synthetic, built by `synth_symbols_font.py` (fontTools 4.65); no upstream font data | MIT OR Apache-2.0 (the repository's) | n/a |

`MaconGallerySymbols.ttf` is the fallback for the icon glyphs that Be Vietnam Pro does not have (`Icon::glyph` in
`src/icons.rs`): U+2193, U+2315, U+25B8, U+25BE, U+25CB, U+25CF, U+25D0, U+2713, U+2715. It has no U+2318 (`Icon::Command`,
not used by any preview). Rebuild it with `python synth_symbols_font.py MaconGallerySymbols.ttf`; the output is
byte-reproducible. The example fails if a preview draws a glyph that neither font has.

These fonts belong to the example only; the `macon-ui` library does not load them.
