//! NU20 scenes (`.gsc`): read and written through a mirror of the game's symmetric serializer.
//!
//! Format notes: `docs/nu20.md` of the Rebricked mod. Every value is big-endian; chunks carry no size, so a chunk is
//! only found past the one before it by reading that one. Parts whose layout is not known (or whose version the
//! title's layer does not type) are kept as opaque bytes, found by the tag of the next part.

pub mod disp;
pub mod grammar;
pub mod head;
pub mod mesh;
mod scene;
pub mod serial;
pub mod tail;
pub mod umtl;

pub use scene::{Images, Part, Scene, Segment, SegmentInfo};
