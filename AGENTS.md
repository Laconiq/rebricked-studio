# Rebricked Studio

Rules for agents working in this repository: Claude Code reads them through `CLAUDE.md`, ChatGPT (Codex) directly.

A modding toolkit and editor in Rust for the TT Games LEGO titles: `README.md`. The repository is private while it is
being tried out.

## Language

English for code, comments, identifiers, documentation, commit messages, issues and releases. Talking with Bastien in
chat stays in French.

## Sister project: the mod

[Rebricked](https://github.com/Laconiq/lego-potc-rebricked) (local clone `S:\Git\lego-potc-remaster`) is the first
user of this editor. Its "The editor: a sister project" section of `AGENTS.md` holds the shared rules.

- **The mod goes through the editor.** When the mod needs something the editor cannot do, it files an issue here,
  labelled `mod`. That issue links its counterpart there.
- **When a feature is ready to adopt** or a mod tool can be retired, file an issue in the mod repository with the
  `editor` label, linking the issue here.
- **Porting a mod tool**: its Python version (`tools/nu20.py`, `level.py`, `terr.py`, `led.py`, `dat.py`, `lz2k.py`,
  `patchdat.py`, `seamless_patch.py`...) is the reference. The editor must produce byte-identical output before the mod
  retires it. Format findings so far: `docs/nu20.md` in the mod repository.

## Design

- **One version layer per title** from the first commit: never assume LEGO Pirates of the Caribbean (NU20 version 18)
  outside its layer. A chunk version or object count that differs between titles belongs in that layer.
- **Round trip first**: reading then writing an unchanged file gives the same bytes, checked over every file of the
  game, before any editing feature is built on it.
- **Check in the game's own reader before the game**: in the mod repository, `tools/re/emu.py` runs the game's scene
  reader under unicorn (on the mod's `build/exe_mem.bin`). It shows whether a written `.gsc` reads to exactly its
  serialized size and lists every object the game registers. That is how the object counts were established.
- **Smallest real scene to test against**: `levels/compassicons/icon_torch_nxg.gsc` of LEGO Pirates of the Caribbean
  (2 draws, 1 material, 1 texture).
- **Test in game**: a written scene must load AND the level must be left. A wrong object count often passes the load
  and breaks the next level.

## Where things are

- How the crates, layers, opaque parts and object ids work: `docs/architecture.md`. Read it before adding a chunk.
- How to test, including in game from the mod's isolated copy: `docs/testing.md`.
- `rebricked check <game>` after any change to a reader or a writer: every scene must keep round-tripping.

## No game content, ever

`extracted/`, dumps, textures, captures and any file from a game are never committed. Tests needing game files read a
local install given by an environment variable and are skipped without it. Public CI runs on synthetic files only.

## Branches

`main`: the working branch, commits go straight there without a PR. Linear history, rebase only, never a merge
commit. Conventional Commits in English.

## Issues

The backlog is the issue list of `Laconiq/rebricked-studio`. No parallel list in a file. Same workflow as the mod:

- **Record**: the `create-ticket` skill of the `workflow` plugin, or `gh issue create` in English with a type label and
  a domain label. Everything noticed and left for later goes there.
- **Work on**: the `work` skill of the same plugin (`/work 1`). Configuration: `.claude/toolkit.json` and
  `.claude/toolkit/work.md`.
- **Close**: `Closes #1` in the commit message; the issue closes when the commit lands on `main`.
- "What is left to do?": answer from `gh issue list`.
