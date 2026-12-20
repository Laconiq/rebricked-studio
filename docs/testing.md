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
REBRICKED_POTC="<Steam library>/steamapps/common/LEGO® Pirates of the Caribbean The Video Game" \
  cargo test --workspace --release
```

| Test | What it checks |
|---|---|
| `every_archive_index_round_trips` | the 6 indexes written back byte for byte |
| `every_file_decompresses` | every entry of every archive, to its size (about 12 s) |
| `every_scene_round_trips` | the 2,112 `.gsc`, read then written, same bytes |
| `torch_icon_is_fully_typed` | `levels/compassicons/icon_torch_nxg.gsc`: every part typed; 48 objects, as the game's reader registers; 2 draws, 2 vertex and 1 index buffers, 1 material, 1 texture, `MESH` numbered from the count (first id 10) |
| `levels_are_fully_typed` | `hub_a` and `1-1portroyal_a`: every part typed, 6,136 and 5,084 objects as the game's reader registers, same bytes |
| `torch_icon_colour_change_is_kept` | a material's colour changed: 2 bytes differ, read back, other parts unchanged |

`rebricked check <game> [regex] [--decompress]` runs the same round trip. It also prints which parts are typed and why
the others are opaque, with the smallest scene for each reason (the one to study next). Results on 2026-12-20: 2,112 of
2,112 scenes identical. Every part after `UMTL` (`LMDT`, `CPUS`, `DLGT`, `TANB`, `ALA3`, `PORT`, `BSCB`, `IVOL`,
`IVL5`, `META`) is typed in every scene but one (`editor_things`, whose `DISP` is version 7). Typed elsewhere: the head
and `BNDS` in 1,927 scenes, `TXGH` 1,937, `MESH` 2,035, `UMTL` 1,863 (versions 0x37 and 0x38, which read the same),
`DISP` 2,017. The other scenes keep older chunk versions, still opaque (issue #5).

## Against the Python tools of the mod

These comparisons were run once for milestone 1 (#2), with throwaway scripts in the mod's `build/`:

- `rebricked extract` against `dat.load`: 50 random files, 40 of them LZ2K, all identical.
- the mod's `remaster/PATCH.DAT`: `patchdat.read` then `build` gives it back. `rebricked patch --base` reads it
  the same way.

## In the game's own reader

The mod's `tools/re/emu.py` runs the game's chunk readers under unicorn on `build/exe_mem.bin`. On
`1-1portroyal_a_nxg.gsc`, the original and the edited `UMTL` read the same: 112 materials, 113 objects. Both then stop
in `BCSH` unless the emulator gives the renderer a shader cache (mod issue #190, fixed on the mod's branch
`fix/emu-shader-cache`); with it, every scene read so far ends where its serialized size says.

The mod's `tools/re/emu_tree.py` (same branch) logs every call and read of the game's reader, indented by call depth. Each grammar in `tail.rs` was read off such a trace, then checked against the disassembly for the version
tests.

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

## Releasing

Set `version` in the workspace `Cargo.toml`, commit, then push a tag `v<version>` (a suffix such as `v0.2.0-rc.1` makes a
pre-release). `.github/workflows/release.yml` refuses a tag that does not name the workspace version, builds and tests
the CLI for Windows x86_64, Linux x86_64 and macOS (Apple Silicon and Intel), publishes
`rebricked-<tag without v>-<target>.<zip|tar.gz>` with a `.sha256` each, then downloads every asset on its own system,
checks it and runs `--version`. `rebricked update` installs the latest stable release (`--check` only tells, `--tag`
picks one); it was tried end to end against a test pre-release on 2026-12-20.
