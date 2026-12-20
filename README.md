# Rebricked Studio

A modding toolkit and editor for the TT Games LEGO titles: edit their maps, build new ones and add characters, in files
that each game's own engine runs.

Status: early. LEGO Pirates of the Caribbean archives and scenes are read and written back byte for byte; editing is
limited to a few values.

## What it will be

- **A format crate**: read and write the game files (archives, scenes `.gsc`, ground collision `.dno`, level files
  `.led`, gizmos `.giz`, AI and scripts, characters), with one version layer per title.
- **A command line tool**: inspect, extract, patch, and convert to and from glTF.
- **A Python module** used by a Blender add-on, which is the modelling editor.
- **Later, its own editor window** for what Blender does poorly: gizmos, triggers, scripts, camera rails, roster.

## Use

```bash
cargo build --release
rebricked info <game folder>                        # archives, files by kind
rebricked info <game folder> levels/.../x_nxg.gsc   # a scene: its chunks, typed or opaque, objects, materials
rebricked extract <game folder> <regex> <folder>    # decompresses the matching files
rebricked check <game folder> [regex]               # round trip: every index, every scene (--decompress: every file)
rebricked patch PATCH.DAT path=file... [--base PATCH.DAT]
rebricked scene rewrite|set-colour ...
```

`--game potc` names the title layer when it cannot be found from the files.

## Layout

- `crates/rebricked-format`: the formats. `layers/` holds one layer per title (archive index version, path hash, chunk
  versions whose layout is known); `archive/` the `GAME*.DAT` index, LZ2K and `PATCH.DAT`; `nu20/` the scenes, read
  and written through a mirror of the game's serializer. A part of a scene whose layout or version is not known stays as
  opaque bytes, found by the tag of the next part, so every scene round-trips.
- `crates/rebricked-cli`: the `rebricked` command.

Design and rules for new formats and titles: [docs/architecture.md](docs/architecture.md). Tests, the checks against
the mod's Python tools and the in-game test: [docs/testing.md](docs/testing.md).

Tests that need the game read its folder from `REBRICKED_POTC` and are skipped without it:

```bash
REBRICKED_POTC="<game folder>" cargo test --workspace --release
```

## Games

First LEGO Pirates of the Caribbean (NU20 version 18), the test bench of
[Rebricked](https://github.com/Laconiq/lego-potc-rebricked), which is built with this tool. Next LEGO Star Wars: The
Complete Saga, then the other titles of the same engine generation, up to the newest one the formats allow.

## No game content

This repository holds no file from any game: nothing extracted, no texture, no dump. Tests that need game files read
them from a local install. Public CI runs on synthetic files only. You need your own copy of each game.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option.

LEGO is a trademark of the LEGO Group. This project is not affiliated with, endorsed or sponsored by the LEGO Group, TT
Games or Warner Bros. Games.
