//! `UMTL` (`0x48c100`), versions 0x2f to 0x38: the materials, and the shader cache `BCSH` (`0x53bd10`) read inside
//! it.
//!
//! A material (`0x48b470`) has a fixed layout apart from its name and its two vertex declarations. Its fields are
//! listed in [`MATERIAL`] in file order, under the names of the mod's `tools/nu20.py` (`u_xxx`: role unknown, named
//! after its offset in the game's 0xdd0-byte material). [`MATERIAL`] is the layout of version 0x38; [`rule`] says
//! which fields, or which of their elements, an older version leaves out (kept as zero, or empty, in memory). Each
//! rule was read off the game's version tests and checked against the reads of a material of that version.

use super::serial::{Reader, Writer};
use crate::error::{Result, format};

#[derive(Clone, Copy, Debug)]
pub enum Code {
    U32(usize),
    F32(usize),
    U8(usize),
    U16(usize),
    /// A byte array: the name and its terminating zero.
    Name,
    /// A vertex declaration (`0x4772a0`): a u32 count, then per element a u8 key and a u16 `format << 8 | offset`.
    Declaration,
    /// Texture layers: two u8 then four floats each.
    Layers(usize),
}

use Code::*;

/// One material of version 0x38, field by field.
pub const MATERIAL: &[(&str, Code)] = &[
    ("u_aa4", U32(1)),
    ("stage_setup", U32(14)),
    ("u_flag0", U8(1)),
    ("u_ad8", U32(1)),
    ("u_stage_a", U32(3)),
    ("u_b20", U8(1)),
    ("u_b21", U8(1)),
    ("stage_pairs", U32(28)),
    ("stage_flags", U8(57)),
    ("u_b30", U8(4)),
    ("u_fc", U32(2)),
    ("u_104", U8(1)),
    ("u_105", U32(1)),
    ("u_109", U32(14)),
    // indices into TXGH, ffffffff for none; slot 0 is the colour map, also in colour_texture
    ("textures", U32(16)),
    ("u_b98", U32(10)),
    ("u_bc0", F32(10)),
    ("u_be8", U32(14)),
    ("layers", Layers(4)),
    // diffuse colour, ARGB
    ("colour", U32(1)),
    ("u_c94", U32(3)),
    // before 0x31: four floats the game turns into bytes (0x47e840)
    ("u_old_colour", F32(4)),
    ("u_ca0", U8(1)),
    ("u_ca4", F32(4)),
    ("u_cb4", U32(6)),
    ("u_ccc", F32(3)),
    ("u_cd8", U32(1)),
    ("u_cdc", F32(10)),
    ("u_d0c", U32(4)),
    ("u_d1c", F32(24)),
    ("name", Name),
    ("u_d74", U32(1)),
    // keys of the BCSH entries
    ("shaders", U32(30)),
    ("declaration", Declaration),
    ("declaration2", Declaration),
    ("u_a8c", U32(1)),
    ("u_14c", F32(1)),
    ("u_d88", U8(5)),
    ("u_d89", U8(1)),
    // blend (byte 0), alpha test (byte 1 bit 2, reference byte 3), two sides (byte 4 bit 1)
    ("render_bits", U8(17)),
    // before 0x32 the game reads 30 bytes here (0x474320's older branch): render_bits then these
    ("u_render_old", U8(13)),
    ("u_old_d90", F32(3)),
    ("u_da0", U32(4)),
    ("u_old_dac", F32(1)),
    ("colour_texture", U32(1)),
    ("u_old_db0", U32(1)),
    ("u_db4", U8(1)),
    ("u_db5", U8(1)),
    ("u_db8", U16(2)),
    ("u_a90", U8(1)),
    ("u_a91", U8(1)),
    ("u_a94", F32(4)),
    ("u_tail", U32(2)),
    ("u_dbc", U8(8)),
    ("id", U32(1)),
    ("u_dc0", U32(1)),
];

/// Which versions hold a field: from `since`, before `until`, and elements `(index, since)` present only from a later
/// version.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub since: u32,
    pub until: u32,
    pub late: &'static [(usize, u32)],
}

pub fn rule(field: &str) -> Rule {
    let r = |since, until, late| Rule { since, until, late };
    match field {
        "u_flag0" => r(0x30, u32::MAX, &[]),
        "stage_flags" => r(0, u32::MAX, &[(9, 0x33), (56, 0x32)]),
        "shaders" => r(
            0,
            u32::MAX,
            &[
                (24, 0x33),
                (25, 0x33),
                (26, 0x33),
                (27, 0x33),
                (28, 0x33),
                (29, 0x33),
            ],
        ),
        "u_a8c" => r(0x34, u32::MAX, &[]),
        "u_dbc" => r(0, u32::MAX, &[(7, 0x37)]),
        "u_old_colour" | "u_old_d90" | "u_old_dac" => r(0, 0x31, &[]),
        "u_render_old" | "u_old_db0" => r(0, 0x32, &[]),
        _ => r(0, u32::MAX, &[]),
    }
}

impl Rule {
    fn holds(&self, version: u32) -> bool {
        (self.since..self.until).contains(&version)
    }

    fn element(&self, i: usize, version: u32) -> bool {
        self.late
            .iter()
            .all(|&(j, since)| j != i || version >= since)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    U32(Vec<u32>),
    F32(Vec<f32>),
    U8(Vec<u8>),
    U16(Vec<u16>),
    Name(Vec<u8>),
    Declaration(Vec<(u8, u16)>),
    Layers(Vec<(u8, u8, [f32; 4])>),
}

/// A material: one value per field of [`MATERIAL`], in the same order.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub values: Vec<Value>,
}

fn field_index(name: &str) -> Option<usize> {
    MATERIAL.iter().position(|(n, _)| *n == name)
}

impl Material {
    pub fn get(&self, name: &str) -> Option<&Value> {
        field_index(name).map(|i| &self.values[i])
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Value> {
        field_index(name).map(|i| &mut self.values[i])
    }

    /// The first u32 of a u32 field.
    pub fn u32(&self, name: &str) -> Option<u32> {
        match self.get(name)? {
            Value::U32(v) => v.first().copied(),
            _ => None,
        }
    }

    pub fn name(&self) -> String {
        match self.get("name") {
            Some(Value::Name(b)) => {
                crate::archive::latin1(b.split(|&c| c == 0).next().unwrap_or_default())
            }
            _ => String::new(),
        }
    }

    fn read(r: &mut Reader, version: u32) -> Result<Material> {
        let mut values = Vec::with_capacity(MATERIAL.len());
        for &(name, code) in MATERIAL {
            let rule = rule(name);
            if !rule.holds(version) {
                values.push(match code {
                    U32(_) => Value::U32(Vec::new()),
                    F32(_) => Value::F32(Vec::new()),
                    U8(_) => Value::U8(Vec::new()),
                    U16(_) => Value::U16(Vec::new()),
                    _ => unreachable!("{name} is always read"),
                });
                continue;
            }
            let has = |i| rule.element(i, version);
            values.push(match code {
                U32(n) => Value::U32(
                    (0..n)
                        .map(|i| if has(i) { r.u32() } else { Ok(0) })
                        .collect::<Result<_>>()?,
                ),
                F32(n) => Value::F32((0..n).map(|_| r.f32()).collect::<Result<_>>()?),
                U8(n) => Value::U8(
                    (0..n)
                        .map(|i| if has(i) { r.u8() } else { Ok(0) })
                        .collect::<Result<_>>()?,
                ),
                U16(n) => Value::U16((0..n).map(|_| r.u16()).collect::<Result<_>>()?),
                Name => Value::Name(r.bytes()?),
                Declaration => {
                    let at = r.p;
                    let n = r.u32()?;
                    if n > 64 {
                        return format(at, format!("vertex declaration of {n} elements"));
                    }
                    Value::Declaration(
                        (0..n)
                            .map(|_| Ok((r.u8()?, r.u16()?)))
                            .collect::<Result<_>>()?,
                    )
                }
                Layers(n) => Value::Layers(
                    (0..n)
                        .map(|_| Ok((r.u8()?, r.u8()?, r.f32s::<4>()?)))
                        .collect::<Result<_>>()?,
                ),
            });
        }
        Ok(Material { values })
    }

    fn write(&self, w: &mut Writer, version: u32) {
        for (v, &(name, _)) in self.values.iter().zip(MATERIAL) {
            let rule = rule(name);
            if !rule.holds(version) {
                continue;
            }
            let has = |i| rule.element(i, version);
            match v {
                Value::U32(v) => v
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| has(i))
                    .for_each(|(_, &x)| w.u32(x)),
                Value::F32(v) => w.f32s(v),
                Value::U8(v) => v
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| has(i))
                    .for_each(|(_, &x)| w.u8(x)),
                Value::U16(v) => v.iter().for_each(|&x| w.u16(x)),
                Value::Name(b) => w.bytes(b),
                Value::Declaration(d) => {
                    w.u32(d.len() as u32);
                    for &(k, x) in d {
                        w.u8(k);
                        w.u16(x);
                    }
                }
                Value::Layers(l) => {
                    for (a, b, f) in l {
                        w.u8(*a);
                        w.u8(*b);
                        w.f32s(f);
                    }
                }
            }
        }
    }
}

/// An entry of the shader cache: type (5, 4, or 7 for a stub), the key named by materials, the two programs.
#[derive(Clone, Debug, PartialEq)]
pub struct Shader {
    pub kind: u32,
    pub key: u32,
    pub vertex: Vec<u8>,
    pub pixel: Vec<u8>,
    pub tail: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShaderCache {
    pub version: u32,
    pub shaders: Vec<Shader>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Materials {
    pub version: u32,
    pub count: u32,
    pub materials: Vec<Material>,
    /// The u8 before `BCSH`: the cache follows when it is not 0.
    pub flag: u8,
    pub shaders: Option<ShaderCache>,
    /// Two u32 of the owner (`+0x28`, `+0x2c`).
    pub tail: [u32; 2],
}

impl Materials {
    /// The chunk's pointer (`0x4cf7d0`) and the chunk.
    pub fn read(r: &mut Reader, typed_bcsh: impl Fn(u32) -> bool) -> Result<Option<Materials>> {
        r.pointer(|r| {
            let version = r.chunk("UMTL")?;
            let count = r.u32()?;
            let materials = r.array(|r| Material::read(r, version))?;
            let flag = r.u8()?;
            let shaders = if flag != 0 {
                let at = r.p;
                let version = r.chunk("BCSH")?;
                if !typed_bcsh(version) {
                    return format(at, format!("BCSH version {version}"));
                }
                let n = r.u32()?;
                let mut shaders = Vec::new();
                for _ in 0..n {
                    let (kind, key, vs, ps) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
                    let vertex = r.raw(vs as usize)?.to_vec();
                    let pixel = r.raw(ps as usize)?.to_vec();
                    shaders.push(Shader {
                        kind,
                        key,
                        vertex,
                        pixel,
                        tail: r.u32()?,
                    });
                }
                Some(ShaderCache { version, shaders })
            } else {
                None
            };
            Ok(Materials {
                version,
                count,
                materials,
                flag,
                shaders,
                tail: r.u32s::<2>()?,
            })
        })
    }

    pub fn write(this: &Option<Materials>, w: &mut Writer) {
        w.pointer(this, |w, m| {
            w.chunk("UMTL", m.version);
            w.u32(m.count);
            w.array(&m.materials, |w, x| x.write(w, m.version));
            match &m.shaders {
                None => w.u8(0),
                Some(c) => {
                    w.u8(m.flag.max(1));
                    w.chunk("BCSH", c.version);
                    w.u32(c.shaders.len() as u32);
                    for s in &c.shaders {
                        w.u32s(&[s.kind, s.key, s.vertex.len() as u32, s.pixel.len() as u32]);
                        w.raw(&s.vertex);
                        w.raw(&s.pixel);
                        w.u32(s.tail);
                    }
                }
            }
            w.u32s(&m.tail);
        });
    }
}
