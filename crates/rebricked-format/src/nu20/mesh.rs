//! `MESH` (`0x4ce510`): the draws of a scene, with their vertex and index buffers.
//!
//! Buffers are shared between draws: the first draw to use one holds it, the next ones reference it by object id.
//! Ids are global to the file, so the chunk keeps `first_id`, the id of its own pointer; the writer numbers every
//! object again from it and writes each reference from the object it names, never from a stored number.

use std::collections::HashMap;

use super::serial::{Header, Reader, Writer};
use crate::error::{Result, format};

/// A vertex buffer (`0x518c00`): usage, vertex count, declaration, then `stride * count` bytes, big-endian.
#[derive(Clone, Debug, PartialEq)]
pub struct VertexBuffer {
    pub usage: u32,
    pub count: u32,
    /// Per element: key (position, normal, colour, UV...) and `format << 8 | offset`.
    pub elements: Vec<(u8, u16)>,
    pub data: Vec<u8>,
}

/// Size in bytes of a vertex element format (`0x49f450`): 1 to 4 floats, half2, half4, otherwise 4 bytes.
pub fn element_size(format: u8) -> usize {
    match format {
        0..=4 => format as usize * 4,
        6 => 8,
        _ => 4,
    }
}

impl VertexBuffer {
    pub fn stride(&self) -> usize {
        self.elements
            .iter()
            .map(|&(_, v)| element_size((v >> 8) as u8))
            .sum()
    }
}

/// An index buffer (`0x518b30`): usage, index count, index size (2), then the indices.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexBuffer {
    pub usage: u32,
    pub count: u32,
    pub size: u32,
    pub data: Vec<u8>,
}

/// How a use of a buffer was written when it was a reference: the top bits and the count after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefForm {
    pub top: u32,
    pub count: Option<u32>,
}

impl Default for RefForm {
    /// The form the game's writer uses: `0xc0000000 | (id + 1)`, then a count of 1.
    fn default() -> Self {
        RefForm {
            top: 0xc000_0000,
            count: Some(1),
        }
    }
}

/// A draw's use of a buffer: its index in [`Mesh::vertex_buffers`] or [`Mesh::index_buffers`]. The first use of a
/// buffer, in file order, writes it; the others write a reference of the form kept here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferUse {
    pub index: usize,
    pub form: RefForm,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub vb: Option<BufferUse>,
    /// Byte offset of the stream in its buffer.
    pub offset: u32,
}

/// Blend shapes hung from a draw (`0x51a3f0`): null in every scene of LEGO Pirates of the Caribbean.
#[derive(Clone, Debug, PartialEq)]
pub struct Morph {
    pub a: u32,
    pub old: Option<u32>,
    pub next: Option<Box<Morph>>,
    pub points: Vec<[f32; 3]>,
    pub flag: Option<u8>,
    pub vectors: Vec<[f32; 4]>,
    pub b: Option<u32>,
    pub pairs: Vec<(u16, u16)>,
    pub bytes: Vec<u8>,
    pub words: Vec<u32>,
}

/// The depth-only copy of a draw (shadow and depth passes), version 0x2f.
#[derive(Clone, Debug, PartialEq)]
pub struct Depth {
    pub u34: u32,
    pub vb: Option<BufferUse>,
    pub u3c: u32,
    /// Vertices of the depth copy.
    pub u40: u32,
    pub ib: Option<BufferUse>,
    pub base: u32,
    pub first: u32,
    /// `base` read a second time (`0x51e514`).
    pub base2: u32,
}

/// One draw (`0x51e310`): an indexed triangle list over its streams.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    pub streams: Vec<Stream>,
    pub instance_streams: Vec<Stream>,
    pub ib: Option<BufferUse>,
    pub first: u32,
    pub count: u32,
    pub base: u32,
    pub primitive: u16,
    pub vertices: u32,
    pub u1c: u32,
    pub bytes: Vec<u8>,
    pub morph: Option<Morph>,
    /// Version 6 and later: u32, centre and extent.
    pub bounds: Option<(u32, [f32; 4], [f32; 4])>,
    /// Version 8 and later: sqrt(mean triangle area / pi).
    pub radius: Option<f32>,
    pub depth: Option<Depth>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub version: u32,
    /// Global id of the chunk's pointer, the first object of the chunk.
    pub first_id: u32,
    pub draws: Vec<Draw>,
    pub vertex_buffers: Vec<VertexBuffer>,
    pub index_buffers: Vec<IndexBuffer>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Vb,
    Ib,
}

struct Parse {
    /// Local id (from the chunk's pointer) -> buffer.
    objects: HashMap<u32, (Kind, usize)>,
    vbs: Vec<VertexBuffer>,
    ibs: Vec<IndexBuffer>,
    /// References read: (global id, kind), in file order.
    refs: Vec<(u32, Kind)>,
}

fn vertex_buffer(r: &mut Reader) -> Result<VertexBuffer> {
    let usage = r.u32()?;
    let count = r.u32()?;
    let n = r.u32()?;
    let mut elements = Vec::with_capacity(n.min(64) as usize);
    for _ in 0..n {
        elements.push((r.u8()?, r.u16()?));
    }
    let mut vb = VertexBuffer {
        usage,
        count,
        elements,
        data: Vec::new(),
    };
    vb.data = r.raw(vb.stride() * count as usize)?.to_vec();
    Ok(vb)
}

fn index_buffer(r: &mut Reader) -> Result<IndexBuffer> {
    let (usage, count, size) = (r.u32()?, r.u32()?, r.u32()?);
    let data = r.raw(count as usize * size as usize)?.to_vec();
    Ok(IndexBuffer {
        usage,
        count,
        size,
        data,
    })
}

/// A pointer to a buffer: new, or a reference resolved once the chunk is read. A reference keeps its global id in
/// `index` until then.
fn buffer_use(r: &mut Reader, p: &mut Parse, kind: Kind) -> Result<Option<BufferUse>> {
    let at = r.p;
    Ok(match r.header()? {
        Header::Null => None,
        Header::New(1) => {
            let id = r.register();
            let index = match kind {
                Kind::Vb => {
                    p.vbs.push(vertex_buffer(r)?);
                    p.vbs.len() - 1
                }
                Kind::Ib => {
                    p.ibs.push(index_buffer(r)?);
                    p.ibs.len() - 1
                }
            };
            p.objects.insert(id, (kind, index));
            Some(BufferUse {
                index,
                form: RefForm::default(),
            })
        }
        Header::New(n) => return format(at, format!("buffer pointer of {n} items")),
        Header::Ref { raw, count } => {
            p.refs.push((Header::id(raw), kind));
            Some(BufferUse {
                index: usize::MAX,
                form: RefForm {
                    top: raw & 0xc000_0000,
                    count,
                },
            })
        }
    })
}

fn streams(r: &mut Reader, p: &mut Parse) -> Result<Vec<Stream>> {
    r.array(|r| {
        Ok(Stream {
            vb: buffer_use(r, p, Kind::Vb)?,
            offset: r.u32()?,
        })
    })
}

fn morph(r: &mut Reader, version: u32) -> Result<Morph> {
    let a = r.u32()?;
    let old = if version <= 2 { Some(r.u32()?) } else { None };
    let next = r.pointer(|r| morph(r, version))?.map(Box::new);
    let points = r.array(|r| r.f32s::<3>())?;
    let mut m = Morph {
        a,
        old,
        next,
        points,
        flag: None,
        vectors: vec![],
        b: None,
        pairs: vec![],
        bytes: vec![],
        words: vec![],
    };
    if version >= 4 {
        m.flag = Some(r.u8()?);
        m.vectors = r.array(|r| r.f32s::<4>())?;
    }
    if version >= 5 {
        m.b = Some(if version <= 6 {
            r.u8()? as u32
        } else {
            r.u32()?
        });
        m.pairs = r.array(|r| Ok((r.u16()?, r.u16()?)))?;
        if version > 6 {
            m.bytes = r.bytes()?;
            m.words = r.array(|r| r.u32())?;
        }
    }
    Ok(m)
}

fn draw(r: &mut Reader, p: &mut Parse, version: u32) -> Result<Draw> {
    let streams_ = streams(r, p)?;
    let instance_streams = streams(r, p)?;
    let ib = buffer_use(r, p, Kind::Ib)?;
    let (first, count, base) = (r.u32()?, r.u32()?, r.u32()?);
    let primitive = r.u16()?;
    let (vertices, u1c) = (r.u32()?, r.u32()?);
    let bytes = r.bytes()?;
    let morph_ = r.pointer(|r| morph(r, version))?;
    let bounds = if version >= 6 {
        Some((r.u32()?, r.f32s::<4>()?, r.f32s::<4>()?))
    } else {
        None
    };
    let radius = if version >= 8 { Some(r.f32()?) } else { None };
    let depth = if version >= 0x2f {
        Some(Depth {
            u34: r.u32()?,
            vb: buffer_use(r, p, Kind::Vb)?,
            u3c: r.u32()?,
            u40: r.u32()?,
            ib: buffer_use(r, p, Kind::Ib)?,
            base: r.u32()?,
            first: r.u32()?,
            base2: r.u32()?,
        })
    } else {
        None
    };
    Ok(Draw {
        streams: streams_,
        instance_streams,
        ib,
        first,
        count,
        base,
        primitive,
        vertices,
        u1c,
        bytes,
        morph: morph_,
        bounds,
        radius,
        depth,
    })
}

impl Mesh {
    /// Reads the chunk from its pointer header. `counted_id`: the global id of the pointer when the objects before it
    /// were all counted; without it, or without references to check it, the id is found from the references.
    /// Returns the chunk (None for a null pointer) and the objects it registers.
    pub fn read(r: &mut Reader, counted_id: Option<u32>) -> Result<(Option<Mesh>, u32)> {
        let start = r.objects;
        let at = r.p;
        let mut sub = Reader::new(r.d, r.p);
        let mesh = match sub.header()? {
            Header::Null => None,
            Header::New(1) => {
                sub.register();
                let version = sub.chunk("MESH")?;
                let mut p = Parse {
                    objects: HashMap::new(),
                    vbs: vec![],
                    ibs: vec![],
                    refs: vec![],
                };
                let draws = sub.array(|r| draw(r, &mut p, version))?;
                let first_id = calibrate(&p, counted_id).ok_or_else(|| crate::Error::Format {
                    at,
                    what: "the references of MESH name no buffer of their kind".into(),
                })?;
                let mut mesh = Mesh {
                    version,
                    first_id,
                    draws,
                    vertex_buffers: p.vbs,
                    index_buffers: p.ibs,
                };
                let mut refs = p.refs.iter();
                let mut fix = |u: &mut Option<BufferUse>| {
                    if let Some(u) = u {
                        if u.index == usize::MAX {
                            let (id, _) = refs.next().unwrap();
                            u.index = p.objects[&(id - first_id)].1;
                        }
                    }
                };
                for d in &mut mesh.draws {
                    for s in d.streams.iter_mut().chain(d.instance_streams.iter_mut()) {
                        fix(&mut s.vb);
                    }
                    fix(&mut d.ib);
                    if let Some(dp) = &mut d.depth {
                        fix(&mut dp.vb);
                        fix(&mut dp.ib);
                    }
                }
                Some(mesh)
            }
            h => return format(at, format!("unexpected MESH pointer {h:?}")),
        };
        r.p = sub.p;
        r.objects = start + sub.objects;
        Ok((mesh, sub.objects))
    }

    pub fn write(this: &Option<Mesh>, w: &mut Writer) {
        let Some(m) = this else {
            w.u32(0);
            return;
        };
        w.new_object(1);
        w.chunk("MESH", m.version);
        let mut vb_ids: HashMap<usize, u32> = HashMap::new();
        let mut ib_ids: HashMap<usize, u32> = HashMap::new();
        let mut use_vb = |w: &mut Writer, u: &Option<BufferUse>| {
            buffer(w, u, &mut vb_ids, |w, i| write_vb(w, &m.vertex_buffers[i]))
        };
        w.array(&m.draws, |w, d| {
            for list in [&d.streams, &d.instance_streams] {
                w.array(list, |w, s| {
                    use_vb(w, &s.vb);
                    w.u32(s.offset);
                });
            }
            buffer(w, &d.ib, &mut ib_ids, |w, i| {
                write_ib(w, &m.index_buffers[i])
            });
            w.u32s(&[d.first, d.count, d.base]);
            w.u16(d.primitive);
            w.u32s(&[d.vertices, d.u1c]);
            w.bytes(&d.bytes);
            w.pointer(&d.morph, |w, mo| write_morph(w, mo, m.version));
            if let Some((u70, c, e)) = &d.bounds {
                w.u32(*u70);
                w.f32s(c);
                w.f32s(e);
            }
            if let Some(rad) = d.radius {
                w.f32(rad);
            }
            if let Some(dp) = &d.depth {
                w.u32(dp.u34);
                use_vb(w, &dp.vb);
                w.u32s(&[dp.u3c, dp.u40]);
                buffer(w, &dp.ib, &mut ib_ids, |w, i| {
                    write_ib(w, &m.index_buffers[i])
                });
                w.u32s(&[dp.base, dp.first, dp.base2]);
            }
        });
    }
}

/// The global id of the chunk's pointer: the counted one if every reference then names a buffer of its kind, else
/// the smallest that does. Without references any id gives the same bytes: the counted one, or 0.
fn calibrate(p: &Parse, counted: Option<u32>) -> Option<u32> {
    let fits = |base: u32| {
        p.refs.iter().all(|&(id, kind)| {
            id.checked_sub(base)
                .and_then(|l| p.objects.get(&l))
                .is_some_and(|&(k, _)| k == kind)
        })
    };
    if p.refs.is_empty() {
        return Some(counted.unwrap_or(0));
    }
    if let Some(c) = counted.filter(|&c| fits(c)) {
        return Some(c);
    }
    let (id, kind) = p.refs[0];
    let mut bases: Vec<u32> = p
        .objects
        .iter()
        .filter(|(_, (k, _))| *k == kind)
        .filter_map(|(&l, _)| id.checked_sub(l))
        .collect();
    bases.sort();
    bases.into_iter().find(|&b| fits(b))
}

fn buffer(
    w: &mut Writer,
    u: &Option<BufferUse>,
    ids: &mut HashMap<usize, u32>,
    write: impl FnOnce(&mut Writer, usize),
) {
    let Some(u) = u else {
        w.u32(0);
        return;
    };
    match ids.get(&u.index) {
        Some(&id) => w.header(Header::Ref {
            raw: u.form.top | (id + 1),
            count: u.form.count,
        }),
        None => {
            let id = w.new_object(1).unwrap();
            ids.insert(u.index, id);
            write(w, u.index);
        }
    }
}

fn write_vb(w: &mut Writer, vb: &VertexBuffer) {
    w.u32s(&[vb.usage, vb.count, vb.elements.len() as u32]);
    for &(k, v) in &vb.elements {
        w.u8(k);
        w.u16(v);
    }
    w.raw(&vb.data);
}

fn write_ib(w: &mut Writer, ib: &IndexBuffer) {
    w.u32s(&[ib.usage, ib.count, ib.size]);
    w.raw(&ib.data);
}

fn write_morph(w: &mut Writer, m: &Morph, version: u32) {
    w.u32(m.a);
    if version <= 2 {
        w.u32(m.old.unwrap_or(0));
    }
    w.pointer(&m.next, |w, n| write_morph(w, n, version));
    w.array(&m.points, |w, p| w.f32s(p));
    if version >= 4 {
        w.u8(m.flag.unwrap_or(0));
        w.array(&m.vectors, |w, v| w.f32s(v));
    }
    if version >= 5 {
        let b = m.b.unwrap_or(0);
        if version <= 6 {
            w.u8(b as u8);
        } else {
            w.u32(b);
        }
        w.array(&m.pairs, |w, &(x, y)| {
            w.u16(x);
            w.u16(y);
        });
        if version > 6 {
            w.bytes(&m.bytes);
            w.array(&m.words, |w, &x| w.u32(x));
        }
    }
}
