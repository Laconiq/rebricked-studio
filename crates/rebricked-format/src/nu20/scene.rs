use super::disp::Display;
use super::grammar::{Ctx, G, Value};
use super::head::{Bounds, Head, Items, Textures};
use super::mesh::Mesh;
use super::serial::{Reader, Writer};
use super::tail;
use super::umtl::Materials;
use crate::error::{Error, Result, format};
use crate::layers::{self, Layer};

/// The parts of a scene in the order the game reads them (`0x4d7a90`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// `NU20`, `INFO`, `NTBL`.
    Head,
    /// `TXGH`, behind a pointer.
    Textures,
    /// The item list before `BNDS`.
    Items,
    /// `BNDS`, inline.
    Bounds,
    /// `MESH`, behind a pointer.
    Mesh,
    /// `UMTL`, behind a pointer.
    Materials,
    /// `LMDT`, behind a pointer.
    Lightmaps,
    /// `CPUS`, behind a pointer.
    Cpus,
    /// `DISP`, inline.
    Display,
    /// `DLGT` behind a pointer, and two arrays after it.
    Lights,
    /// `TANB` and a float.
    Tanb,
    /// `ALA3`, behind a pointer.
    Ala3,
    /// `PORT`, and a pointer after it.
    Port,
    /// `BSCB`.
    Bscb,
    /// `IVOL`, behind a pointer.
    Ivol,
    /// `IVL5`, and three fields after it.
    Ivl5,
    /// `META`, and a pointer after it: the end of the serialized scene.
    Meta,
}

const PARTS: [Part; 17] = [
    Part::Head,
    Part::Textures,
    Part::Items,
    Part::Bounds,
    Part::Mesh,
    Part::Materials,
    Part::Lightmaps,
    Part::Cpus,
    Part::Display,
    Part::Lights,
    Part::Tanb,
    Part::Ala3,
    Part::Port,
    Part::Bscb,
    Part::Ivol,
    Part::Ivl5,
    Part::Meta,
];

impl Part {
    /// How the start of the part is found when the one before it could not be read: a pointer to a chunk
    /// (`u32 1` then the tag) or a chunk read inline.
    fn signature(self) -> Option<(bool, &'static str)> {
        match self {
            Part::Textures => Some((true, "TXGH")),
            Part::Bounds => Some((false, "BNDS")),
            Part::Mesh => Some((true, "MESH")),
            Part::Materials => Some((true, "UMTL")),
            Part::Lightmaps => Some((true, "LMDT")),
            Part::Cpus => Some((true, "CPUS")),
            Part::Display => Some((false, "DISP")),
            Part::Lights => Some((true, "DLGT")),
            Part::Tanb => Some((false, "TANB")),
            Part::Ala3 => Some((true, "ALA3")),
            Part::Port => Some((false, "PORT")),
            Part::Bscb => Some((false, "BSCB")),
            Part::Ivol => Some((true, "IVOL")),
            Part::Ivl5 => Some((false, "IVL5")),
            Part::Meta => Some((false, "META")),
            _ => None,
        }
    }

    /// The grammar of a part read field by field (`grammar`), if it is one.
    fn grammar(self) -> Option<G> {
        Some(match self {
            Part::Lightmaps => tail::lightmaps(),
            Part::Cpus => tail::cpus(),
            Part::Lights => tail::lights(),
            Part::Tanb => tail::tanb(),
            Part::Ala3 => tail::ala3(),
            Part::Port => tail::port(),
            Part::Bscb => tail::bscb(),
            Part::Ivol => tail::ivol(),
            Part::Ivl5 => tail::ivl5(),
            Part::Meta => tail::meta(),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Head(Head),
    Textures(Option<Textures>),
    Items(Items),
    Bounds(Bounds),
    Mesh(Option<Mesh>),
    Materials(Option<Materials>),
    Display(Box<Display>),
    /// A part read with its grammar (`tail`).
    Typed(Part, Value),
    /// Parts kept as they are: their bytes, and why they are not typed.
    Opaque {
        parts: Vec<Part>,
        bytes: Vec<u8>,
        reason: String,
    },
}

impl Segment {
    pub fn label(&self) -> String {
        match self {
            Segment::Head(_) => "NU20 INFO NTBL".into(),
            Segment::Textures(_) => "TXGH".into(),
            Segment::Items(_) => "items".into(),
            Segment::Bounds(_) => "BNDS".into(),
            Segment::Mesh(_) => "MESH".into(),
            Segment::Materials(_) => "UMTL".into(),
            Segment::Display(_) => "DISP".into(),
            Segment::Typed(p, _) => format!("{p:?}"),
            Segment::Opaque { parts, .. } => {
                format!(
                    "opaque {}",
                    parts
                        .iter()
                        .map(|p| format!("{p:?}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            }
        }
    }
}

/// Where a segment was in the file read, and the objects it registered (unknown for an opaque one).
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentInfo {
    pub start: usize,
    pub end: usize,
    pub objects: Option<u32>,
}

/// The DDS images after the serialized scene, one per texture.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Images {
    /// Bytes before the first image (none in the game's files).
    pub prefix: Vec<u8>,
    pub dds: Vec<Vec<u8>>,
}

const DDS: &[u8] = b"DDS \x7c\0\0\0";

impl Images {
    fn split(d: &[u8]) -> Images {
        let mut starts: Vec<usize> = Vec::new();
        let mut at = 0;
        while let Some(i) = find(d, DDS, at) {
            starts.push(i);
            at = i + 4;
        }
        let Some(&first) = starts.first() else {
            return Images {
                prefix: d.to_vec(),
                dds: vec![],
            };
        };
        let mut dds = Vec::new();
        for (k, &s) in starts.iter().enumerate() {
            dds.push(d[s..*starts.get(k + 1).unwrap_or(&d.len())].to_vec());
        }
        Images {
            prefix: d[..first].to_vec(),
            dds,
        }
    }
}

fn find(d: &[u8], pat: &[u8], from: usize) -> Option<usize> {
    if from >= d.len() {
        return None;
    }
    d[from..]
        .windows(pat.len())
        .position(|w| w == pat)
        .map(|i| i + from)
}

#[derive(Clone)]
pub struct Scene {
    pub layer: &'static dyn Layer,
    pub segments: Vec<Segment>,
    pub images: Images,
    /// Whether the objects before `MESH` were all counted and agree with its references: the writer then numbers
    /// `MESH` from its own count, so that a change before it moves the ids.
    pub mesh_counted: bool,
    /// Where each segment was in the file read.
    pub info: Vec<SegmentInfo>,
}

impl std::fmt::Debug for Scene {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scene")
            .field("layer", &self.layer.id())
            .field("segments", &self.segments.len())
            .finish()
    }
}

/// The `NU20` version of a scene (the u32 after its tag at offset 8).
pub fn nu20_version(d: &[u8]) -> Result<u32> {
    if d.get(8..12) != Some(b"02UN") {
        return format(8, "not a NU20 scene");
    }
    Ok(u32::from_be_bytes(d[12..16].try_into().unwrap()))
}

impl Scene {
    /// Reads a scene; the layer is the one named, or the one of its `NU20` version.
    pub fn parse(d: &[u8], layer: Option<&'static dyn Layer>) -> Result<Scene> {
        let version = nu20_version(d)?;
        let layer = match layer {
            Some(l) => l,
            None => layers::for_nu20(version).ok_or_else(|| {
                Error::Invalid(format!(
                    "no layer for NU20 version {version}: name the game (`--game`)"
                ))
            })?,
        };
        let size =
            u32::from_be_bytes(d.get(..4).ok_or(Error::Eof(0))?.try_into().unwrap()) as usize;
        let end = 4 + size;
        if end > d.len() {
            return format(
                0,
                format!("serialized size {size:#x} past the end of the file"),
            );
        }
        let body = &d[..end];
        let mut r = Reader::new(body, 4);
        let mut segments = Vec::new();
        let mut info = Vec::new();
        let mut counted = true;
        let mut mesh_counted = false;
        let mut i = 0;
        while i < PARTS.len() {
            let (start, objects) = (r.p, r.objects);
            let part = PARTS[i];
            match read_part(part, &mut r, layer, version, counted.then_some(objects)) {
                Ok(seg) => {
                    if let Segment::Mesh(Some(m)) = &seg {
                        mesh_counted = counted && m.first_id == objects;
                    }
                    segments.push(seg);
                    info.push(SegmentInfo {
                        start,
                        end: r.p,
                        objects: Some(r.objects - objects),
                    });
                    i += 1;
                }
                Err(e) => {
                    let (next, at) = next_part(body, start, i);
                    segments.push(Segment::Opaque {
                        parts: PARTS[i..next].to_vec(),
                        bytes: body[start..at].to_vec(),
                        reason: e.to_string(),
                    });
                    info.push(SegmentInfo {
                        start,
                        end: at,
                        objects: None,
                    });
                    r.p = at;
                    counted = false;
                    i = next;
                }
            }
        }
        if r.p != end {
            return format(
                r.p,
                format!("the scene ends at {:#x}, its size says {end:#x}", r.p),
            );
        }
        Ok(Scene {
            layer,
            segments,
            images: Images::split(&d[end..]),
            mesh_counted,
            info,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new(0);
        w.u32(0);
        let mut counted = true;
        let version = self.nu20_version();
        for s in &self.segments {
            match s {
                Segment::Head(h) => h.write(&mut w),
                Segment::Textures(t) => Textures::write(t, &mut w),
                Segment::Items(x) => x.write(&mut w, version),
                Segment::Bounds(b) => b.write(&mut w),
                Segment::Mesh(m) => {
                    if let Some(m) = m {
                        if !(counted && self.mesh_counted) {
                            w.objects = m.first_id;
                        }
                    }
                    Mesh::write(m, &mut w);
                }
                Segment::Materials(m) => Materials::write(m, &mut w),
                Segment::Display(x) => x.write(&mut w),
                Segment::Typed(_, v) => v.write(&mut w),
                Segment::Opaque { bytes, .. } => {
                    w.raw(bytes);
                    counted = false;
                }
            }
        }
        let size = (w.b.len() - 4) as u32;
        w.b[..4].copy_from_slice(&size.to_be_bytes());
        w.raw(&self.images.prefix);
        for i in &self.images.dds {
            w.raw(i);
        }
        w.b
    }

    pub fn nu20_version(&self) -> u32 {
        self.segments
            .iter()
            .find_map(|s| {
                if let Segment::Head(h) = s {
                    Some(h.nu20_version)
                } else {
                    None
                }
            })
            .unwrap_or(self.layer.nu20_version())
    }

    pub fn mesh(&self) -> Option<&Mesh> {
        self.segments.iter().find_map(|s| {
            if let Segment::Mesh(Some(m)) = s {
                Some(m)
            } else {
                None
            }
        })
    }

    pub fn materials(&self) -> Option<&Materials> {
        self.segments.iter().find_map(|s| {
            if let Segment::Materials(Some(m)) = s {
                Some(m)
            } else {
                None
            }
        })
    }

    pub fn materials_mut(&mut self) -> Option<&mut Materials> {
        self.segments.iter_mut().find_map(|s| {
            if let Segment::Materials(Some(m)) = s {
                Some(m)
            } else {
                None
            }
        })
    }

    pub fn textures(&self) -> Option<&Textures> {
        self.segments.iter().find_map(|s| {
            if let Segment::Textures(Some(t)) = s {
                Some(t)
            } else {
                None
            }
        })
    }

    pub fn display(&self) -> Option<&Display> {
        self.segments.iter().find_map(|s| {
            if let Segment::Display(d) = s {
                Some(d.as_ref())
            } else {
                None
            }
        })
    }
}

fn untyped<T>(layer: &dyn Layer, at: usize, tag: &str, version: u32) -> Result<T> {
    format(
        at,
        format!(
            "{tag} version {version:#x} has no known layout for {}",
            layer.name()
        ),
    )
}

/// Peeks the version of a chunk at `at` (pointer: after the u32 header), checking that the layer types it.
fn check_version(r: &Reader, layer: &dyn Layer, tag: &str, pointer: bool) -> Result<()> {
    let at = r.p + if pointer { 4 } else { 0 };
    if pointer && r.d.get(r.p..r.p + 4) == Some(&[0, 0, 0, 0]) {
        return Ok(());
    }
    let v = r.d.get(at + 4..at + 8).ok_or(Error::Eof(at))?;
    let version = u32::from_be_bytes(v.try_into().unwrap());
    if !layer.typed_chunk(tag, version) {
        return untyped(layer, at, tag, version);
    }
    Ok(())
}

fn read_part(
    part: Part,
    r: &mut Reader,
    layer: &dyn Layer,
    version: u32,
    counted: Option<u32>,
) -> Result<Segment> {
    Ok(match part {
        Part::Head => {
            let h = Head::read(r)?;
            if !layer.typed_chunk("INFO", h.info_version) {
                return untyped(layer, 0x10, "INFO", h.info_version);
            }
            if !layer.typed_chunk("NTBL", h.ntbl_version) {
                return untyped(layer, 0x10, "NTBL", h.ntbl_version);
            }
            Segment::Head(h)
        }
        Part::Textures => {
            check_version(r, layer, "TXGH", true)?;
            Segment::Textures(Textures::read(r)?)
        }
        Part::Items => Segment::Items(Items::read(r, version)?),
        Part::Bounds => {
            check_version(r, layer, "BNDS", false)?;
            Segment::Bounds(Bounds::read(r)?)
        }
        Part::Mesh => {
            check_version(r, layer, "MESH", true)?;
            Segment::Mesh(Mesh::read(r, counted)?.0)
        }
        Part::Materials => {
            check_version(r, layer, "UMTL", true)?;
            Segment::Materials(Materials::read(r, |v| layer.typed_chunk("BCSH", v))?)
        }
        Part::Display => {
            check_version(r, layer, "DISP", false)?;
            Segment::Display(Box::new(Display::read(r)?))
        }
        p => {
            let g = p.grammar().expect("every other part has a grammar");
            Segment::Typed(
                p,
                g.read(
                    r,
                    &Ctx {
                        layer,
                        nu20: version,
                    },
                )?,
            )
        }
    })
}

/// The first later part whose signature is found from `from`: its rank and offset. None found: the end.
fn next_part(d: &[u8], from: usize, i: usize) -> (usize, usize) {
    let mut best = (PARTS.len(), d.len());
    for (j, part) in PARTS.iter().enumerate().skip(i + 1) {
        let Some((pointer, tag)) = part.signature() else {
            continue;
        };
        let rev: Vec<u8> = tag.bytes().rev().collect();
        let mut pat = Vec::new();
        if pointer {
            pat.extend_from_slice(&1u32.to_be_bytes());
        }
        pat.extend_from_slice(&rev);
        let mut at = from;
        while let Some(k) = find(d, &pat, at) {
            // a version follows the tag: a small number
            let v = d
                .get(k + pat.len()..k + pat.len() + 4)
                .map(|v| u32::from_be_bytes(v.try_into().unwrap()));
            if v.is_some_and(|v| v < 0x100) {
                if k < best.1 {
                    best = (j, k);
                }
                break;
            }
            at = k + 1;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::Potc;
    use crate::nu20::head::Texture;
    use crate::nu20::mesh::{BufferUse, Depth, Draw, IndexBuffer, RefForm, Stream, VertexBuffer};

    fn texture(name: &str) -> Texture {
        Texture {
            hash: [7; 16],
            width: 8,
            height: 8,
            u_18: 0,
            flags: [0, 1, 0, 0],
            u_1c: 1,
            u_20: 4,
            u_28: 6,
            u_24: 1,
            u_flag: 0,
            u_38: 0,
            name: format!("{name}\0").into_bytes(),
            u_3c: 0,
            u_40: 0,
            number: 1,
        }
    }

    fn use_(index: usize) -> Option<BufferUse> {
        Some(BufferUse {
            index,
            form: RefForm::default(),
        })
    }

    fn draw(first: u32) -> Draw {
        Draw {
            streams: vec![Stream {
                vb: use_(0),
                offset: 0,
            }],
            instance_streams: vec![],
            ib: use_(0),
            first,
            count: 3,
            base: 0,
            primitive: 0,
            vertices: 3,
            u1c: 0,
            bytes: vec![],
            morph: None,
            bounds: Some((0, [0.5, 0.5, 0.0, 1.0], [0.5, 0.5, 0.0, 0.0])),
            radius: Some(0.3),
            depth: Some(Depth {
                u34: 37,
                vb: use_(1),
                u3c: 0,
                u40: 3,
                ib: use_(0),
                base: 0,
                first: 3,
                base2: 0,
            }),
        }
    }

    /// A small scene made here: two draws sharing their buffers, so the second one holds references.
    fn scene() -> Scene {
        let vb = |n| VertexBuffer {
            usage: 2,
            count: 3,
            elements: vec![(0, 3 << 8)],
            data: vec![n; 36],
        };
        Scene {
            layer: &Potc,
            segments: vec![
                Segment::Head(Head {
                    nu20_version: 18,
                    info_version: 1,
                    info: [b"tool\0".to_vec(), b"date\0".to_vec()],
                    ntbl_version: 0x12,
                    names: b"default_string\0".to_vec(),
                }),
                Segment::Textures(Some(Textures {
                    version: 7,
                    slots: vec![0],
                    entries: vec![texture("a.nut")],
                    u_18: vec![1],
                })),
                Segment::Items(Items {
                    items: vec![],
                    order: vec![0],
                }),
                Segment::Bounds(Bounds {
                    version: 0x12,
                    counts: [1, 1],
                    first: vec![],
                    boxes: vec![[0.0; 4]; 2],
                }),
                Segment::Mesh(Some(Mesh {
                    version: 0x2f,
                    first_id: 10,
                    draws: vec![draw(0), draw(6)],
                    vertex_buffers: vec![vb(1), vb(2)],
                    index_buffers: vec![IndexBuffer {
                        usage: 0,
                        count: 12,
                        size: 2,
                        data: [0, 0, 0, 1, 0, 2].repeat(4),
                    }],
                })),
                Segment::Materials(None),
                Segment::Typed(Part::Lightmaps, Value::Array(vec![])),
                Segment::Typed(Part::Cpus, Value::Array(vec![])),
                Segment::Display(Box::new(Display {
                    version: 8,
                    source: b"scene.mb\0".to_vec(),
                    commands: vec![(0x84, 4, 0), (0x87, 0, 0), (0x8e, 0, 0)],
                    blocks: vec![],
                    u_20: vec![],
                    u_2c: vec![],
                    u_38: vec![],
                    u_44: vec![],
                    u_50: vec![],
                    u_5c: vec![],
                    u_68: vec![],
                    specials: vec![],
                    u_8c: 0,
                    u_90: 0,
                    u_94: vec![],
                    u_a0: vec![],
                    u_ac: vec![],
                    u_b8: vec![],
                    matrices: vec![[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]],
                    sprites: vec![],
                })),
                Segment::Opaque {
                    parts: PARTS[9..].to_vec(),
                    bytes: vec![0, 0, 0, 0],
                    reason: String::new(),
                },
            ],
            images: Images {
                prefix: vec![],
                dds: vec![b"DDS \x7c\0\0\0image".to_vec()],
            },
            mesh_counted: true,
            info: vec![],
        }
    }

    fn reread(s: &Scene) -> Scene {
        let bytes = s.to_bytes();
        let back = Scene::parse(&bytes, None).unwrap();
        assert_eq!(back.to_bytes(), bytes);
        back
    }

    #[test]
    fn written_scene_reads_back() {
        let s = scene();
        let back = reread(&s);
        assert_eq!(back.segments.len(), s.segments.len());
        for (a, b) in back.segments.iter().zip(&s.segments) {
            if !matches!(a, Segment::Opaque { .. }) {
                assert_eq!(a, b);
            }
        }
        assert!(back.mesh_counted);
        assert_eq!(back.images, s.images);
    }

    #[test]
    fn second_draw_references_the_first_draws_buffers() {
        let bytes = scene().to_bytes();
        // the ids before MESH: 3 (head) + 5 (TXGH) + 1 (items) + 1 (BNDS); MESH's pointer is 10, its draw array 11,
        // the first draw's streams 12, its vertex buffer 13, its index buffer 14
        let reference = 0xc000_0000u32 | (13 + 1);
        assert!(
            bytes
                .windows(8)
                .any(|w| w == [reference.to_be_bytes(), 1u32.to_be_bytes()].concat())
        );
    }

    #[test]
    fn a_texture_added_before_mesh_moves_its_references() {
        let mut s = scene();
        if let Segment::Textures(Some(t)) = &mut s.segments[1] {
            t.entries.push(texture("b.nut"));
        }
        let back = reread(&s);
        let mesh = back.mesh().unwrap();
        assert_eq!(mesh.first_id, 11); // the new entry is no object, its name is one
        assert!(back.mesh_counted);
        assert_eq!(mesh.draws[1].streams[0].vb.unwrap().index, 0);
        assert_eq!(mesh.draws[1].depth.as_ref().unwrap().vb.unwrap().index, 1);
    }

    #[test]
    fn an_unknown_version_stays_opaque() {
        let mut bytes = scene().to_bytes();
        let at = bytes.windows(4).position(|w| w == b"PSID").unwrap();
        bytes[at + 7] = 9; // DISP version 9
        let s = Scene::parse(&bytes, None).unwrap();
        assert!(matches!(&s.segments[8], Segment::Opaque { parts, .. } if parts == &PARTS[8..]));
        assert_eq!(s.to_bytes(), bytes);
    }
}
