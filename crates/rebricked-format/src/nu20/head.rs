//! The parts of a scene before `MESH`: the head (`NU20`, `INFO`, `NTBL`), the textures (`TXGH`), the item list and
//! `BNDS`. Their objects count for the ids of `MESH`.

use super::serial::{Reader, Writer};
use crate::error::Result;

/// `NU20` and the two chunks read inside it before the textures: `INFO` (`0x4ceb80`: two strings, the exporter and
/// the date) and `NTBL` (a table of names).
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub nu20_version: u32,
    pub info_version: u32,
    pub info: [Vec<u8>; 2],
    pub ntbl_version: u32,
    pub names: Vec<u8>,
}

impl Head {
    /// From the u32 before `NU20` (the scene's own pointer, not counted as an object).
    pub fn read(r: &mut Reader) -> Result<Head> {
        r.u32()?;
        let nu20_version = r.chunk("NU20")?;
        let info_version = r.chunk("INFO")?;
        let info = [r.bytes()?, r.bytes()?];
        let ntbl_version = r.chunk("NTBL")?;
        let names = r.bytes()?;
        Ok(Head {
            nu20_version,
            info_version,
            info,
            ntbl_version,
            names,
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.u32(1);
        w.chunk("NU20", self.nu20_version);
        w.chunk("INFO", self.info_version);
        w.bytes(&self.info[0]);
        w.bytes(&self.info[1]);
        w.chunk("NTBL", self.ntbl_version);
        w.bytes(&self.names);
    }
}

/// A texture header (`0x4cf0b0`); its image is the DDS file of the same rank after the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    /// Hash of the content.
    pub hash: [u8; 16],
    pub width: u32,
    pub height: u32,
    pub u_18: u32,
    pub flags: [u8; 4],
    pub u_1c: u32,
    /// Mip levels.
    pub u_20: u32,
    pub u_28: u32,
    pub u_24: u32,
    pub u_flag: u8,
    pub u_38: u32,
    /// Source path of the texture (`.nut`), or `Lightmap`, with its terminating zero.
    pub name: Vec<u8>,
    /// From `TXGH` version 6 (0 before).
    pub u_3c: u32,
    pub u_40: u32,
    /// 1, 2, 3... over the named textures, 0 for a lightmap. From `TXGH` version 7 (0 before).
    pub number: u16,
}

/// `TXGH` (`0x4d2580`): three arrays, read by `0x4cda40`, `0x4d1c20` and `0x4cdf60`. The first holds a u32 per
/// texture (0 in the game's files), the second the headers, the third u32 values (`[1]` in `icon_torch`, empty in
/// camera scenes; role unknown).
#[derive(Clone, Debug, PartialEq)]
pub struct Textures {
    pub version: u32,
    pub slots: Vec<u32>,
    pub entries: Vec<Texture>,
    pub u_18: Vec<u32>,
}

impl Textures {
    /// The chunk's pointer (`0x4d2680`) and the chunk.
    pub fn read(r: &mut Reader) -> Result<Option<Textures>> {
        r.pointer(|r| {
            let version = r.chunk("TXGH")?;
            let slots = r.array(|r| r.u32())?;
            let entries = r.array(move |r| {
                Ok(Texture {
                    hash: r.raw(16)?.try_into().unwrap(),
                    width: r.u32()?,
                    height: r.u32()?,
                    u_18: r.u32()?,
                    flags: r.raw(4)?.try_into().unwrap(),
                    u_1c: r.u32()?,
                    u_20: r.u32()?,
                    u_28: r.u32()?,
                    u_24: r.u32()?,
                    u_flag: r.u8()?,
                    u_38: r.u32()?,
                    name: r.bytes()?,
                    u_3c: if version >= 6 { r.u32()? } else { 0 },
                    u_40: if version >= 6 { r.u32()? } else { 0 },
                    number: if version >= 7 { r.u16()? } else { 0 },
                })
            })?;
            let u_18 = r.array(|r| r.u32())?;
            Ok(Textures {
                version,
                slots,
                entries,
                u_18,
            })
        })
    }

    pub fn write(this: &Option<Textures>, w: &mut Writer) {
        w.pointer(this, |w, t| {
            w.chunk("TXGH", t.version);
            w.array(&t.slots, |w, &s| w.u32(s));
            w.array(&t.entries, |w, e| {
                w.raw(&e.hash);
                w.u32s(&[e.width, e.height, e.u_18]);
                w.raw(&e.flags);
                w.u32s(&[e.u_1c, e.u_20, e.u_28, e.u_24]);
                w.u8(e.u_flag);
                w.u32(e.u_38);
                w.bytes(&e.name);
                if t.version >= 6 {
                    w.u32s(&[e.u_3c, e.u_40]);
                }
                if t.version >= 7 {
                    w.u16(e.number);
                }
            });
            w.array(&t.u_18, |w, &x| w.u32(x));
        });
    }
}

/// The list between `TXGH` and `BNDS` (`0x4d18f0`, then `0x4cc980`): items of a key and points (`0x4ce290`), then an
/// array of u16, a permutation of the items of `BNDS` in the game's files.
#[derive(Clone, Debug, PartialEq)]
pub struct Items {
    /// Key: a u32 from `NU20` version 12, a u16 before.
    pub items: Vec<(u32, Vec<[f32; 3]>)>,
    pub order: Vec<u16>,
}

impl Items {
    pub fn read(r: &mut Reader, nu20_version: u32) -> Result<Items> {
        let items = r.array(|r| {
            let key = if nu20_version >= 0xc {
                r.u32()?
            } else {
                r.u16()? as u32
            };
            Ok((key, r.array(|r| r.f32s::<3>())?))
        })?;
        let order = r.array(|r| r.u16())?;
        Ok(Items { items, order })
    }

    pub fn write(&self, w: &mut Writer, nu20_version: u32) {
        w.array(&self.items, |w, (key, points)| {
            if nu20_version >= 0xc {
                w.u32(*key);
            } else {
                w.u16(*key as u16);
            }
            w.array(points, |w, p| w.f32s(p));
        });
        w.array(&self.order, |w, &v| w.u16(v));
    }
}

/// `BNDS`, inline: two counts, then two arrays of vec4. The second holds two per box: centre and radius, half extent
/// and 1.0, the world box of a block of `DISP`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounds {
    pub version: u32,
    pub counts: [u32; 2],
    pub first: Vec<[f32; 4]>,
    pub boxes: Vec<[f32; 4]>,
}

impl Bounds {
    pub fn read(r: &mut Reader) -> Result<Bounds> {
        let version = r.chunk("BNDS")?;
        let counts = r.u32s::<2>()?;
        let first = r.array(|r| r.f32s::<4>())?;
        let boxes = r.array(|r| r.f32s::<4>())?;
        Ok(Bounds {
            version,
            counts,
            first,
            boxes,
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.chunk("BNDS", self.version);
        w.u32s(&self.counts);
        w.array(&self.first, |w, v| w.f32s(v));
        w.array(&self.boxes, |w, v| w.f32s(v));
    }
}
