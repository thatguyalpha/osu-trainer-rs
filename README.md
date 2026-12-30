# osu-trainer-rs

Fast, single-binary Rust rewrite of [FunOrange/osu-trainer](https://github.com/FunOrange/osu-trainer) for modifying osu! beatmap difficulty and speed — no external `.exe`/`.dll` runtime dependencies.

![](assets/gui.png)

## Added Features

- **Remove LNs** — Change all Long Notes in a Mania map to normal Notes.
- **Full LN — FLN** — Convert notes in a Mania map into Long Notes, overriding existing LNs to match the configured release gap and minimum LN length (default `1/4` beat snap each, configurable by beat snap or ms).
- **Full LN — INV** — Same as FLN, but leaves existing Long Notes untouched.

## Build

```sh
cargo build --release
```

Outputs a standalone executable at `target/release/osu-trainer.exe`.

## Notes

- Use profiles and hotkeys to create maps without alt-tabbing.
- Search `osutrainer` in osu! to find generated maps.
- Generated MP3s add up (~2–3 MB each); delete unused maps in osu!, then use **More! → Delete Unused MP3s**.

Special thanks to [Craftplacer](https://github.com/Craftplacer) for the original UI design.

## Licenses
This project uses the following projects:
- [Font Awesome](https://fontawesome.com/), [licensed under the CC BY 4.0 License](https://creativecommons.org/licenses/by/4.0/)
- [Comfortaa](https://fonts.google.com/specimen/Comfortaa), [licensed under the Open Font License](https://scripts.sil.org/cms/scripts/page.php?site_id=nrsi&id=OFL)
- [osu-resources](https://github.com/ppy/osu-resources), [licensed under the CC BY 4.0 License](https://creativecommons.org/licenses/by-nc/4.0/legalcode)
- [oppai-ng](https://github.com/Francesco149/oppai-ng), [licensed under the Unlicense](https://github.com/Francesco149/oppai-ng/blob/master/UNLICENSE)
- [ProcessMemoryDataFinder](https://github.com/Piotrekol/ProcessMemoryDataFinder), [licensed under GPL-3.0](https://github.com/Piotrekol/ProcessMemoryDataFinder/blob/master/LICENSE)
- [LAME](https://lame.sourceforge.io/)
