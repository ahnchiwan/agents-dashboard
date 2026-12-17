# Monitor fonts

The monitor embeds the same font subsets as the `agents-web` UI, so the text
looks the same on every Windows machine. Glyphs outside these ranges fall back
to egui's built-in fonts.

| File | Font | Ranges |
|---|---|---|
| `caskaydia-mono-{regular,bold}.ttf` | CaskaydiaMono Nerd Font 2407.024 (Nerd Fonts v3.5.1) | Latin, Latin-1, Latin Extended-A, punctuation, currency, arrows, math, technical, box drawing, shapes, symbols, dingbats |
| `noto-sans-mono-cjk-kr-{regular,bold}.otf` | Noto Sans Mono CJK KR 2.004 (`NotoSansCJK-*.ttc`, face index 6) | Hangul syllables, Hangul Jamo, compatibility Jamo, CJK symbols and punctuation |

Nerd Font icons (Private Use Area) are not included. The files are the
`agents-web` WOFF2 subsets decompressed to plain TrueType / OpenType, for
example with fontTools:

```sh
python3 -c "import sys; from fontTools.ttLib import TTFont; f = TTFont(sys.argv[1]); f.flavor = None; f.save(sys.argv[2])" in.woff2 out.ttf
```

Both fonts are licensed under the SIL Open Font License 1.1; see
`OFL-CaskaydiaMono.txt` and `OFL-NotoSansCJK.txt`.
