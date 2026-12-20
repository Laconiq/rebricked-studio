# Architecture

How the format crate is built, and the rules every new format or title follows.

## Crates

| Crate | What it holds |
|---|---|
| `rebricked-format` | Reading and writing game files. No command line, no printing. |
| `rebricked-cli` | The `rebricked` binary: `info`, `extract`, `check`, `patch`, `scene`. |

The Python module (PyO3, for Blender) and the editor window will be crates of their own.

## Version layers

`layers/` holds one layer per title, behind the `Layer` trait. Everything a title does its own way is answered
there:

- the `NU20` version of its scenes (18 for LEGO Pirates of the Caribbean);
- the version of its archive index (-4);
- the hash of archive paths (FNV-1a with the title's multiplier, 0x199933 for POTC);
- which `(chunk, version)` pairs have a known layout (`typed_chunk`).

Code outside `layers/` never names a title. A chunk reader tests the version it read (`version >= 6`, as the game's code
does). The layer decides whether that version is trusted. A new title is a new file in `layers/` plus the chunk
versions it brings.

The layer is found from the files (`layers::for_nu20`, `layers::for_archive`). `--game <id>` forces it.

## Archives (`archive/`)

- `Index` keeps the whole index: entries, the name tree, the names, the hashes and the bytes after them.
  `to_bytes` writes it back byte for byte.
- `Index::files` walks the name tree the way the mod's `dat.py` does. A path found in several `GAME*.DAT` keeps the
  last one, in file name order.
- `lz2k::decompress` ports `lz2k.py`, with table lookups instead of bit-by-bit decoding. The crate has no compressor:
  `GAME*.DAT` are read, never written.
- `patch::build` / `patch::read`: `PATCH.DAT`, files stored uncompressed, byte-identical to `patchdat.py`. The game reads
  `upd:\PATCH.DAT` first, which the mod maps to `remaster\`.
- `read_at` reads at an offset without a shared cursor, so threads share one open archive.

## Scenes (`nu20/`)

### The serializer (`serial.rs`)

The game reads and writes a scene with one symmetric serializer. Values are big-endian and chunks carry no size.
`Reader` and `Writer` mirror its primitives.

The u32 before every array or pointer is a `Header` (`0x4cc6d0`):

| Stored | Meaning |
|---|---|
| `0` | empty array, null pointer |
| top bits `00` | a new array of that many items (a pointer is 1). The game registers it in its object table **before** reading its items |
| top bits `11` or `01` | a reference to object `(h & 0x3fffffff) - 1`, then a u32 count |
| top bits `10` | a reference, count 1 |

The game's writer always writes `0xc0000000 | (id + 1)` then the count. A reference read from a file keeps its own form
(`RefForm`), so a file written another way still round-trips.

**Object ids** count every new array, pointer and byte array, from the start of the scene. The scene's own pointer
(the u32 1 at offset 4) is not counted.

### Parts of a scene (`scene.rs`)

The game reads a scene in a fixed order (`0x4d7a90`). `Scene` keeps it as a list of `Segment`s:

| Part | Typed by | Notes |
|---|---|---|
| Head: `NU20`, `INFO`, `NTBL` | `head::Head` | 3 objects: two `INFO` strings, the name table |
| `TXGH`, behind a pointer | `head::Textures` | three arrays: `0x4cda40` (u32 per texture), `0x4d1c20` (headers), `0x4cdf60` (u32) |
| item list | `head::Items` | `0x4d18f0` (key, float3 points) then `0x4cc980` (u16) |
| `BNDS`, inline | `head::Bounds` | two counts, two vec4 arrays |
| `MESH`, behind a pointer | `mesh::Mesh` | draws and their shared buffers |
| `UMTL`, behind a pointer | `umtl::Materials` | materials and `BCSH` |
| `LMDT`, `CPUS`, behind pointers | `tail` grammars | lightmaps (11 or 10 u32 each); `CPUS` empty in every file |
| `DISP`, inline | `disp::Display` | display list, placements |
| `DLGT`, `TANB`, `ALA3`, `PORT`, `BSCB`, `IVOL`, `IVL5`, `META` | `tail` grammars, one part each | see below |
| DDS images, after the serialized size | `Images` | split at each `DDS ` magic |

**Grammars.** The parts after `UMTL` (apart from `DISP`) have little logic of their own: `grammar::G` describes
one in a few lines (u8, u16, u32, f32, arrays, pointers, byte strings, chunks, fields present from a `NU20` version),
and the same description reads it into a `grammar::Value` tree and counts its objects. The tree writes itself back.
A branch never met in a file is `G::Unknown`: reaching it fails, and the part stays opaque instead of being guessed.
An array stored as a reference is kept as a `Value::Ref`, as written. A layout that depends on values read before (the
`ANI9` curves, whose data follows a list of codes) is a `G::Custom` reader; its value writes itself back like any other.
`tail.rs` holds the grammars, each with the address of the game's reader it follows. Every part starts with a chunk,
so an untyped part is found again by its signature and does not take the next ones with it.

**Opaque fallback.** A part is opaque when it has no reader yet, when the layer does not type its version, or when its
reader fails. Its end is found by searching for the next part's signature:

- for a part behind a pointer, `u32 1` followed by its tag stored backwards;
- for an inline part, the reversed tag followed by a small version.

The opaque segment keeps those bytes and the reason, which `rebricked info` prints. Every scene therefore
round-trips. What is opaque cannot be edited, and the objects inside it are not counted.

### MESH and its references

`MESH` is the only part whose references matter: draws share vertex and index buffers. The first draw to use a buffer
holds it, the next ones reference it by id.

- `Mesh::read` keeps every buffer once, in `vertex_buffers` / `index_buffers`. Each draw holds a `BufferUse`: the index
  of the buffer and, for a reference, the form it was stored in.
- `first_id` is the global id of the chunk's pointer. When every part before `MESH` is typed, it is their object count.
  That count must make every reference name a buffer of the right kind, and it does in all 1,927 scenes whose head is
  typed. Otherwise `first_id` is found from the references, as the mod's `nu20.Reader.resolve` does.
- `Mesh::write` numbers the objects again from `first_id`. It writes the first use of a buffer in full and every
  later use as a reference to the id it got. References are never copied from the file.
- `Scene::to_bytes` takes `first_id` from its own count when everything before `MESH` is typed (`mesh_counted`). Adding
  a texture before `MESH` therefore moves its references. The test `a_texture_added_before_mesh_moves_its_references`
  checks it.

### Materials

A version 0x38 material has a fixed layout apart from its name and its two vertex declarations. `umtl::MATERIAL` lists
its fields in file order, with the names of the mod's `nu20.py`. `Material` keeps one `Value` per field and gives access
by name (`get`, `get_mut`, `u32`, `name`). Slot 0 of `textures` and `colour_texture` must stay equal: every material of
the game has them equal.

### Floats

Floats go through `f32::from_bits` / `to_bits`, which keep every bit pattern. The round trip over every scene checks it.

## Adding a format or a chunk

1. Find the game's reader (`tools/re/exe.py dis` in the mod) and follow it function by function. The mod's
   `tools/re/emu.py` logs every read of a chunk.
2. Write the reader and the writer side by side; register objects where the game does.
3. Declare the version in the layer (`typed_chunk`).
4. `rebricked check <game>`: every scene must keep round-tripping, and the "Opaque" list must shrink.
5. Record the findings in the mod's `docs/nu20.md` (the shared format notes) and here when they change the design.
