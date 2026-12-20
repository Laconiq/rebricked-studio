//! A small grammar for the chunks read field by field with no logic of their own: a chunk is described once, and
//! the same description reads it into a [`Value`] tree and counts its objects. The tree writes itself back.
//!
//! The game's readers are followed function by function (the mod's `tools/re/emu.py` logs every read). A branch not
//! seen in any file yet is [`G::Unknown`]: reading it fails, so the part stays opaque instead of being guessed.

use super::serial::{Reader, Writer};
use crate::error::{Result, format};
use crate::layers::Layer;

/// How a value is read.
#[derive(Clone, Debug)]
pub enum G {
    U8,
    U16,
    U32,
    F32,
    /// Fields one after the other.
    Seq(Vec<G>),
    /// An array (`0x4cc6d0` or `0x486140`): its items, none for a null header. Registered before its items.
    Array(Box<G>),
    /// A pointer: an array of one item, or null.
    Ptr(Box<G>),
    /// A byte array (`0x4879f0`): strings keep their terminating zero.
    Bytes,
    /// A chunk read inline: its tag (stored backwards), its version, then the body the version gives.
    Chunk(&'static str, fn(u32) -> G),
    /// Present from this `NU20` version on.
    Since(u32, Box<G>),
    /// A branch whose layout is not known yet.
    Unknown(&'static str),
}

/// What was read, in the shape of its grammar.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    U8(u8),
    U16(u16),
    U32(u32),
    /// A float, kept as its bits so that every value round-trips.
    F32(u32),
    Seq(Vec<Value>),
    /// An array or a pointer: empty for a null header.
    Array(Vec<Value>),
    Bytes(Vec<u8>),
    Chunk {
        tag: &'static str,
        version: u32,
        body: Box<Value>,
    },
    /// A [`G::Since`] field absent at this `NU20` version.
    Absent,
}

pub fn seq(v: impl IntoIterator<Item = G>) -> G {
    G::Seq(v.into_iter().collect())
}

pub fn array(item: G) -> G {
    G::Array(Box::new(item))
}

pub fn ptr(item: G) -> G {
    G::Ptr(Box::new(item))
}

pub fn since(version: u32, g: G) -> G {
    G::Since(version, Box::new(g))
}

/// `n` times the same field.
pub fn times(n: usize, g: G) -> impl Iterator<Item = G> {
    std::iter::repeat_n(g, n)
}

pub struct Ctx<'l> {
    pub layer: &'l dyn Layer,
    pub nu20: u32,
}

impl G {
    pub fn read(&self, r: &mut Reader, cx: &Ctx) -> Result<Value> {
        Ok(match self {
            G::U8 => Value::U8(r.u8()?),
            G::U16 => Value::U16(r.u16()?),
            G::U32 => Value::U32(r.u32()?),
            G::F32 => Value::F32(r.u32()?),
            G::Seq(fields) => Value::Seq(
                fields
                    .iter()
                    .map(|g| g.read(r, cx))
                    .collect::<Result<_>>()?,
            ),
            G::Array(item) => Value::Array(r.array(|r| item.read(r, cx))?),
            G::Ptr(item) => Value::Array(r.pointer(|r| item.read(r, cx))?.into_iter().collect()),
            G::Bytes => Value::Bytes(r.bytes()?),
            G::Chunk(tag, body) => {
                let at = r.p;
                let version = r.chunk(tag)?;
                if !cx.layer.typed_chunk(tag, version) {
                    return format(
                        at,
                        format!(
                            "{tag} version {version:#x} has no known layout for {}",
                            cx.layer.name()
                        ),
                    );
                }
                Value::Chunk {
                    tag,
                    version,
                    body: Box::new(body(version).read(r, cx)?),
                }
            }
            G::Since(v, g) => {
                if cx.nu20 >= *v {
                    g.read(r, cx)?
                } else {
                    Value::Absent
                }
            }
            G::Unknown(what) => return format(r.p, format!("{what}: layout not known yet")),
        })
    }
}

impl Value {
    pub fn write(&self, w: &mut Writer) {
        match self {
            Value::U8(v) => w.u8(*v),
            Value::U16(v) => w.u16(*v),
            Value::U32(v) | Value::F32(v) => w.u32(*v),
            Value::Seq(fields) => fields.iter().for_each(|f| f.write(w)),
            Value::Array(items) => w.array(items, |w, x| x.write(w)),
            Value::Bytes(b) => {
                if w.new_object(b.len()).is_some() {
                    w.raw(b);
                }
            }
            Value::Chunk { tag, version, body } => {
                w.chunk(tag, *version);
                body.write(w);
            }
            Value::Absent => {}
        }
    }

    /// The items of an array or a pointer.
    pub fn items(&self) -> &[Value] {
        match self {
            Value::Array(v) => v,
            _ => &[],
        }
    }

    pub fn fields(&self) -> &[Value] {
        match self {
            Value::Seq(v) => v,
            _ => &[],
        }
    }

    /// The body of a chunk.
    pub fn body(&self) -> Option<&Value> {
        match self {
            Value::Chunk { body, .. } => Some(body),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers;

    #[test]
    fn a_chunk_with_arrays_reads_back() {
        let g = seq([
            G::U8,
            array(seq([G::U32, G::F32])),
            G::Bytes,
            since(0x20, G::U16),
            ptr(G::U16),
        ]);
        let mut w = Writer::new(0);
        w.u8(7);
        w.u32(2);
        w.raw(&[0, 0, 0, 1, 0x3f, 0x80, 0, 0, 0, 0, 0, 2, 0x40, 0, 0, 0]);
        w.u32(3);
        w.raw(b"ab\0");
        w.u32(1);
        w.u16(9);
        let cx = Ctx {
            layer: layers::by_id("potc").unwrap(),
            nu20: 18,
        };
        let mut r = Reader::new(&w.b, 0);
        let v = g.read(&mut r, &cx).unwrap();
        assert_eq!(r.p, w.b.len());
        assert_eq!(r.objects, 3);
        assert_eq!(v.fields()[3], Value::Absent);
        let mut back = Writer::new(0);
        v.write(&mut back);
        assert_eq!(back.b, w.b);
        assert_eq!(back.objects, 3);
    }

    #[test]
    fn an_unknown_branch_fails_only_when_reached() {
        let g = array(G::Unknown("item"));
        let cx = Ctx {
            layer: layers::by_id("potc").unwrap(),
            nu20: 18,
        };
        assert!(g.read(&mut Reader::new(&[0, 0, 0, 0], 0), &cx).is_ok());
        assert!(g.read(&mut Reader::new(&[0, 0, 0, 1], 0), &cx).is_err());
    }
}
