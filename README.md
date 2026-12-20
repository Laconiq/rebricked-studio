# Rebricked Studio

A modding toolkit and editor for the TT Games LEGO titles: edit their maps, build new ones and add characters, in files
that each game's own engine runs.

Status: early. Nothing is usable yet.

## What it will be

- **A format crate**: read and write the game files (archives, scenes `.gsc`, ground collision `.dno`, level files
  `.led`, gizmos `.giz`, AI and scripts, characters), with one version layer per title.
- **A command line tool**: inspect, extract, patch, and convert to and from glTF.
- **A Python module** used by a Blender add-on, which is the modelling editor.
- **Later, its own editor window** for what Blender does poorly: gizmos, triggers, scripts, camera rails, roster.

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
