# create-ticket: Rebricked Studio specifics

## Where to look

| Topic | Files |
|---|---|
| Format findings (NU20 v18 scenes, references, object counts) | `docs/nu20.md` in the mod repository |
| Reference implementations | `tools/nu20.py`, `level.py`, `terr.py`, `led.py`, `dat.py`, `lz2k.py` in the mod repository |
| Game's own reader, emulated | `tools/re/emu.py` in the mod repository |
| Known addresses and script actions | `docs/memory/` in the mod repository |

## For a bug

- Name the title, the file (path inside the game archive) and the command that fails.
- Say whether the reference Python tool gives the same result. If it does too, the defect is in the shared finding:
  note it in the mod's `docs/nu20.md` as well.
- A file the game refuses: say whether it fails at load or only when leaving the level.

## For a request from the mod

Label `mod`, and link the issue in `Laconiq/lego-potc-rebricked` that needs it.

## Acceptance criteria

A format change always has a byte-identical round trip over every file of that kind in the title. A file the game reads
also has an in-game check: the level loads and can be left.
