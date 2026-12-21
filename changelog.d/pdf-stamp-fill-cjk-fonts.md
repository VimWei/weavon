### Fixed

- `weavon pdf stamp` and `weavon pdf fill` draw text that Arimo cannot show, such as Chinese or Japanese, in a font pack of `weavon setup --fonts` or in an installed system font. Fonts with CFF outlines, such as Noto Sans CJK, also work. When no font has a glyph for each character, the error names `weavon setup --fonts`.
