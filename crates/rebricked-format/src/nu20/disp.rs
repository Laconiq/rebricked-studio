//! `DISP` (`0x4d22e0`), versions 7 and 8: the display list. Commands (material, lightmap, matrix, draw...), the lists
//! indexed by them, then the placements and the glow sprites.

use super::serial::{Reader, Writer};
use crate::error::{Result, format};

/// A command: opcode, a u8, an argument (`0x4cd830`).
pub type Command = (u8, u8, u32);

/// One entry of the specials (`0x4d1a30`): draws the game draws only on request, with two 4x4 matrices and a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Special {
    pub u_b4: u32,
    pub floats: [f32; 44],
    pub u_b0: u32,
    pub u_b8: u32,
    pub values: Vec<f32>,
    pub u_c8: u32,
    pub u_cc: u32,
    pub u_d0: u16,
    pub u_d2: u16,
}

/// A glow sprite (`0x4d1aa0`): two u32, then points of x, y, z, two sizes and an ARGB colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub a: u32,
    pub b: u32,
    pub points: Vec<([f32; 5], u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub version: u32,
    /// The Maya scene it was exported from, with its terminating zero.
    pub source: Vec<u8>,
    pub commands: Vec<Command>,
    /// One per draw command: a u16, then its material and the index of its command.
    pub blocks: Vec<(u16, Vec<u32>, Vec<u32>)>,
    pub u_20: Vec<u16>,
    pub u_2c: Vec<u32>,
    pub u_38: Vec<f32>,
    /// From version 8 (empty before).
    pub u_44: Vec<f32>,
    pub u_50: Vec<f32>,
    pub u_5c: Vec<(u32, u32)>,
    pub u_68: Vec<(u32, u32, u16, u16, u32)>,
    pub specials: Vec<Special>,
    pub u_8c: u8,
    pub u_90: u32,
    pub u_94: Vec<u8>,
    pub u_a0: Vec<u8>,
    pub u_ac: Vec<(f32, f32)>,
    pub u_b8: Vec<u32>,
    /// Placements: 4 rows of 3 floats, the three axes then the position.
    pub matrices: Vec<[f32; 12]>,
    pub sprites: Vec<Sprite>,
}

fn u32s(r: &mut Reader) -> Result<Vec<u32>> {
    r.array(|r| r.u32())
}

fn f32s(r: &mut Reader) -> Result<Vec<f32>> {
    r.array(|r| r.f32())
}

impl Display {
    pub fn read(r: &mut Reader) -> Result<Display> {
        let version = r.chunk("DISP")?;
        let source = r.bytes()?;
        let commands = r.array(|r| Ok((r.u8()?, r.u8()?, r.u32()?)))?;
        let blocks = r.array(|r| Ok((r.u16()?, u32s(r)?, u32s(r)?)))?;
        let u_20 = r.array(|r| r.u16())?;
        let u_2c = u32s(r)?;
        let u_38 = f32s(r)?;
        // from version 8
        let u_44 = if version >= 8 { f32s(r)? } else { Vec::new() };
        let u_50 = f32s(r)?;
        let u_5c = r.array(|r| Ok((r.u32()?, r.u32()?)))?;
        let u_68 = r.array(|r| Ok((r.u32()?, r.u32()?, r.u16()?, r.u16()?, r.u32()?)))?;
        let specials = r.array(|r| {
            Ok(Special {
                u_b4: r.u32()?,
                floats: r.f32s::<44>()?,
                u_b0: r.u32()?,
                u_b8: r.u32()?,
                values: f32s(r)?,
                u_c8: r.u32()?,
                u_cc: r.u32()?,
                u_d0: r.u16()?,
                u_d2: r.u16()?,
            })
        })?;
        // +0x80 (0x4cf610, version >= 7): empty in every scene read
        let at = r.p;
        if r.u32()? != 0 {
            return format(at, "DISP +0x80 holds items, a layout not read yet");
        }
        let (u_8c, u_90) = (r.u8()?, r.u32()?);
        let (u_94, u_a0) = (r.bytes()?, r.bytes()?);
        let u_ac = r.array(|r| Ok((r.f32()?, r.f32()?)))?;
        let u_b8 = u32s(r)?;
        let matrices = r.array(|r| r.f32s::<12>())?;
        let sprites = r.array(|r| {
            Ok(Sprite {
                a: r.u32()?,
                b: r.u32()?,
                points: r.array(|r| Ok((r.f32s::<5>()?, r.u32()?)))?,
            })
        })?;
        Ok(Display {
            version,
            source,
            commands,
            blocks,
            u_20,
            u_2c,
            u_38,
            u_44,
            u_50,
            u_5c,
            u_68,
            specials,
            u_8c,
            u_90,
            u_94,
            u_a0,
            u_ac,
            u_b8,
            matrices,
            sprites,
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.chunk("DISP", self.version);
        w.bytes(&self.source);
        w.array(&self.commands, |w, &(a, b, c)| {
            w.u8(a);
            w.u8(b);
            w.u32(c);
        });
        w.array(&self.blocks, |w, (a, m, c)| {
            w.u16(*a);
            w.array(m, |w, &x| w.u32(x));
            w.array(c, |w, &x| w.u32(x));
        });
        w.array(&self.u_20, |w, &x| w.u16(x));
        w.array(&self.u_2c, |w, &x| w.u32(x));
        let lists: &[&Vec<f32>] = if self.version >= 8 {
            &[&self.u_38, &self.u_44, &self.u_50]
        } else {
            &[&self.u_38, &self.u_50]
        };
        for l in lists {
            w.array(l, |w, &x| w.f32(x));
        }
        w.array(&self.u_5c, |w, &(a, b)| w.u32s(&[a, b]));
        w.array(&self.u_68, |w, &(a, b, c, d, e)| {
            w.u32s(&[a, b]);
            w.u16(c);
            w.u16(d);
            w.u32(e);
        });
        w.array(&self.specials, |w, s| {
            w.u32(s.u_b4);
            w.f32s(&s.floats);
            w.u32s(&[s.u_b0, s.u_b8]);
            w.array(&s.values, |w, &x| w.f32(x));
            w.u32s(&[s.u_c8, s.u_cc]);
            w.u16(s.u_d0);
            w.u16(s.u_d2);
        });
        w.u32(0);
        w.u8(self.u_8c);
        w.u32(self.u_90);
        w.bytes(&self.u_94);
        w.bytes(&self.u_a0);
        w.array(&self.u_ac, |w, &(a, b)| {
            w.f32(a);
            w.f32(b);
        });
        w.array(&self.u_b8, |w, &x| w.u32(x));
        w.array(&self.matrices, |w, m| w.f32s(m));
        w.array(&self.sprites, |w, s| {
            w.u32s(&[s.a, s.b]);
            w.array(&s.points, |w, (p, c)| {
                w.f32s(p);
                w.u32(*c);
            });
        });
    }
}
