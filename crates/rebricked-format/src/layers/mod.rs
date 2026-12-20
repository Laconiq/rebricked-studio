//! Version layers: one per title. Whatever a title does differently is answered here, so that the readers and writers
//! of `archive` and `nu20` never assume a game.

mod potc;

pub use potc::Potc;

/// What a title does in its own way.
pub trait Layer: Sync {
    /// Short name used on the command line (`potc`).
    fn id(&self) -> &'static str;
    /// Full name of the title.
    fn name(&self) -> &'static str;
    /// Version of the `NU20` chunk at the start of its scenes.
    fn nu20_version(&self) -> u32;
    /// Version stored at the start of the archive index (`-4` for LEGO Pirates of the Caribbean).
    fn archive_index_version(&self) -> i32;
    /// Hash of an archive path, by which the index sorts its entries.
    fn path_hash(&self, path: &str) -> u32;
    /// Whether the layout of this chunk version is known: a chunk that is not stays as opaque bytes.
    fn typed_chunk(&self, tag: &str, version: u32) -> bool;
}

/// Every layer, in the order titles were added.
pub fn all() -> &'static [&'static dyn Layer] {
    &[&Potc]
}

/// The layer named on the command line.
pub fn by_id(id: &str) -> Option<&'static dyn Layer> {
    all().iter().copied().find(|l| l.id() == id)
}

/// The layer whose scenes start with this `NU20` version.
pub fn for_nu20(version: u32) -> Option<&'static dyn Layer> {
    all().iter().copied().find(|l| l.nu20_version() == version)
}

/// The layer whose archives have this index version.
pub fn for_archive(version: i32) -> Option<&'static dyn Layer> {
    all()
        .iter()
        .copied()
        .find(|l| l.archive_index_version() == version)
}

/// FNV-1a with a title's own multiplier, over the path in upper case with backslashes, each character taken as a
/// signed byte (sign extended).
pub(crate) fn fnv_path_hash(path: &str, multiplier: u32) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for c in crate::archive::latin1_upper(&path.replace('/', "\\")) {
        h = (h ^ (c as i8 as i32 as u32)).wrapping_mul(multiplier);
    }
    h
}
