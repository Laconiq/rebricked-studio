//! Read and write the files of the TT Games LEGO titles.
//!
//! Everything that differs between titles goes through a [`layers::Layer`]: the version of the archive index, the hash
//! of archive paths, and the chunk versions whose layout is known. Code outside `layers/` never assumes a title.
//!
//! - [`archive`]: the `GAME*.DAT` archives (index, LZ2K) and `PATCH.DAT`, the archive the game reads first.
//! - [`nu20`]: scenes (`.gsc`), read and written through the game's own symmetric serializer.

pub mod archive;
mod error;
pub mod layers;
pub mod nu20;

pub use error::{Error, Result};
