use super::Layer;

/// LEGO Pirates of the Caribbean: The Video Game (PC, Steam), scenes in NU20 version 18.
///
/// Typed chunk versions: those whose layout was checked against the game's reader (the mod's `docs/nu20.md`). Others
/// exist in the game (older `UMTL`, `DISP` 7) and stay opaque.
pub struct Potc;

impl Layer for Potc {
    fn id(&self) -> &'static str {
        "potc"
    }

    fn name(&self) -> &'static str {
        "LEGO Pirates of the Caribbean"
    }

    fn nu20_version(&self) -> u32 {
        18
    }

    fn archive_index_version(&self) -> i32 {
        -4
    }

    /// The game's own hash (0x472400): FNV-1a with 0x199933 as multiplier.
    fn path_hash(&self, path: &str) -> u32 {
        super::fnv_path_hash(path, 0x0019_9933)
    }

    fn typed_chunk(&self, tag: &str, version: u32) -> bool {
        matches!(
            (tag, version),
            ("INFO", 1)
                | ("NTBL", 0xf..=0x12)
                | ("TXGH", 5..=7)
                | ("BNDS", 0xf..=0x12)
                | ("MESH", 0x2f)
                | ("UMTL", 0x37 | 0x38)
                | ("BCSH", 6)
                | ("DISP", 7 | 8)
                | ("LMDT", 1 | 2)
                | ("CPUS", 1)
                | ("DLGT", 0x15..=0x1b)
                | ("TANB", 4)
                | ("ALA3", 2)
                | ("PORT", 1 | 2)
                | ("PINS", 1)
                | ("BSCB", 2)
                | ("IVOL", 6)
                | ("IVL5", 1)
                | ("IVL4", 3..=6)
                | ("META", 0xf..=0x12)
        )
    }
}
