# Testing

## Without a game

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

These tests use no game files:

| Test | What it covers |
|---|---|
| `nu20::serial` | header forms; arrays registered before their items; reversed chunk tags |
| `archive::lz2k` | stored blocks; a constant table; a block with Huffman tables and a copy |
| `nu20::scene` | a scene built in the test: two draws sharing buffers read back with the same model; a reference written as `0xc0000000 \| (id + 1)` with the expected id; a texture added before `MESH` moves its references; an unknown `DISP` version stays opaque |
| `tests/patch.rs` | `PATCH.DAT` against `tests/data/patch_synthetic.bin`, written by the mod's `patchdat.build` from synthetic files; read then build gives the same archive; the path hash ignores case and separators |

## With the game

Set `REBRICKED_POTC` to the game folder. Without it, these tests print a line and pass.

```bash
REBRICKED_POTC="S:/SteamLibrary/steamapps/common/LEGO® Pirates of the Caribbean The Video Game" \
  cargo test --workspace --release
```

| Test | What it checks |
|---|---|
| `every_archive_index_round_trips` | the 6 indexes written back byte for byte |
| `every_file_decompresses` | every entry of every archive, to its size (about 12 s) |
| `every_scene_round_trips` | the 2,112 `.gsc`, read then written, same bytes |
| `torch_icon_is_fully_typed` | `levels/compassicons/icon_torch_nxg.gsc`: every part typed; 48 objects, as the game's reader registers; 2 draws, 2 vertex and 1 index buffers, 1 material, 1 texture, `MESH` numbered from the count (first id 10) |
| `torch_icon_colour_change_is_kept` | a material's colour changed: 2 bytes differ, read back, other parts unchanged |

`rebricked check <game> [regex] [--decompress]` runs the same round trip. It also prints which parts are typed and why
the others are opaque. Results on 2026-12-20: 2,112 of 2,112 scenes identical. Typed: head 1,927, `TXGH` 1,937,
`BNDS` 1,927, `MESH` 2,035, `UMTL` 1,771, `DISP` 2,017, `LMDT` and `CPUS` 2,112, `DLGT` 1,720, `TANB` 1,827, `ALA3`
1,450, `PORT` 2,011, `BSCB` 1,930, `IVOL` 2,112, `IVL5` 1,815, `META` 1,863. The rest is older chunk versions and the
entries of the tail chunks not laid out yet (issue #5): lights, `TANB`, `ALA3`, `IVL4`, `BSCB` entries.

## Against the Python tools of the mod

These comparisons were run once for milestone 1 (#2), with throwaway scripts in the mod's `build/`:

- `rebricked extract` against `dat.load`: 50 random files, 40 of them LZ2K, all identical.
- the mod's `remaster/PATCH.DAT`: `patchdat.read` then `build` gives it back. `rebricked patch --base` reads it
  the same way.

## In the game's own reader

The mod's `tools/re/emu.py` runs the game's chunk readers under unicorn on `build/exe_mem.bin`. On
`1-1portroyal_a_nxg.gsc`, the original and the edited `UMTL` read the same: 112 materials, 113 objects. Both then stop
in `BCSH`, at an allocation the emulator does not serve (mod issue #190), so a whole scene cannot be read to its end yet.

## In game

A written scene must load **and the level must be left**: a wrong object count often passes the load and breaks the
next level. This is how the beta test was run, from the mod's folder (rules: its `AGENTS.md`):

1. **Isolated copy** in `build/<task>/game/`.
   - Hard links for `GAME*.DAT` (`cp -l`).
   - The exe copied as `LEGOPirates<Name>.exe`.
   - The other root files copied, `remaster/ui` hard-linked (`cp -rl`), and the small files of `remaster/` copied.
     Leave out `profile/`, `shots/`, `dump/` and the logs.
2. **`GAME` must be an absolute Windows path**: `export GAME=$(cygpath -w "$PWD/build/<task>/game")`. With a
   relative path, the DLL does not find `cmd.txt` and ignores `window=`.
3. **A fresh profile stays on the title screen.** Load a development save first: `tools/saves.sh load 100pourcent`
   (with `GAME` set, it goes into the copy's profile, never the player's save).
4. Write the patch: `rebricked patch <copy>/remaster/PATCH.DAT <archive path>=<scene> --base <installed remaster/PATCH.DAT>`.
   This keeps the mod's own files.
5. Play it, muted and windowed small:
   ```bash
   python tools/game.py start level=Hub_A pads=0 window=960
   python tools/game.py load                  # title screen, then the save: the harbor
   python tools/game.py goto 1-1PortRoyal_A   # the edited level
   python tools/game.py shot <name>
   python tools/game.py goto Hub_A            # leave it
   python tools/game.py goto 1-2Tortuga_A     # the next level must load too
   tools/dev.sh stop
   ```
   `remaster.log` must start with `separate saves`.
6. Look at the captures (`captures/<name>.jpg`), then delete the copy and `build/<task>/`.

Result of milestone 1: `1-1portroyal_a_nxg.gsc` with every textured material set to the crates' texture
(`rebricked scene set-texture <in> all Props_cratesides <out>`). The forge was covered in planks. Leaving to the
harbor, loading Tortuga A and going back to the harbor caused no crash. Changing the diffuse colour of 7 façade
materials showed nothing in the forge's view: either the shader ignores that field or those materials were not in view.
It is not settled.
