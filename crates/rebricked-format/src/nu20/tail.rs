//! The parts read after `UMTL`, apart from `DISP`: lightmaps, `CPUS`, and the chunks after `DISP` up to `META`.
//!
//! Each part starts with a chunk, so that a part not typed yet is found again by its signature and kept opaque on
//! its own. The readers are those of the game's scene reader (`0x4d7a90`), in its order. A branch never met in a
//! file yet is [`G::Unknown`].

use super::grammar::{Ctx, G, Value, array, ptr, seq, since, times};
use super::serial::Reader;
use crate::error::Result;

/// `0x4cdca0` -> `0x50a150`: `LMDT`, one entry per lightmap (`0x509f80`, 0x2c bytes in memory).
pub fn lightmaps() -> G {
    ptr(G::Chunk("LMDT", |v| {
        array(seq(times(6, G::U32)
            .chain(if v >= 2 { Some(G::U32) } else { None })
            .chain(times(4, G::F32))))
    }))
}

/// `0x4d7a20` -> `0x4d3fc0`: `CPUS`, an array of 0xc-byte entries (`0x4d2cf0`). Empty in every scene read so far.
pub fn cpus() -> G {
    ptr(G::Chunk("CPUS", |_| {
        array(G::Unknown("CPUS entry (0x4d2cf0)"))
    }))
}

/// `0x4cdd50` -> `0x48a7f0`: `DLGT`, the lights (`light`); then `0x4cd770` (a byte and four u32 per entry) and
/// `0x4cca40` (u16).
pub fn lights() -> G {
    seq([
        ptr(G::Chunk("DLGT", |v| {
            seq(when(v <= 1, G::U32).into_iter().chain([array(light(v))]))
        })),
        array(seq([G::U8, G::U32, G::U32, G::U32, G::U32])),
        array(G::U16),
    ])
}

fn when(c: bool, g: G) -> Option<G> {
    c.then_some(g)
}

fn vec3() -> G {
    seq(times(3, G::F32))
}

/// `0x488f20`, one light at `DLGT` version `v` (0x340 bytes in memory): the common part (`0x4880e0`), then its own
/// fields. Versions below 0x17 read their flags another way (`0x47fbe0`) and are not laid out yet.
fn light(v: u32) -> G {
    if v < 0x17 {
        return G::Unknown("light before DLGT version 0x17 (0x47fbe0)");
    }
    let mut f = vec![light_base(v), G::U8];
    f.extend(times(4, G::U32));
    f.extend(times(5, G::F32));
    if v >= 0x19 {
        f.extend(times(5, G::F32));
        f.push(G::U8);
    }
    if v >= 0x1a {
        f.extend([G::U8, G::U8]);
    }
    f.extend(when(v >= 0x1b, G::U8));
    f.push(G::U8);
    f.extend(times(3, G::F32));
    f.extend(when(v >= 0x1c, G::U32));
    // the second float is read at every version when reading (written from 0x13 on)
    f.extend([G::F32, G::F32, G::F32]);
    f.extend(when(v >= 0x14, G::F32));
    f.extend([
        G::F32,
        G::U8,
        G::F32,
        G::F32,
        G::U32,
        G::F32,
        G::U8,
        G::F32,
        G::F32,
    ]);
    if v >= 0x18 {
        f.extend(times(3, G::U8));
    }
    seq(f)
}

/// `0x4880e0`: the part shared by lights: name, flags, placement, colours and ranges.
fn light_base(v: u32) -> G {
    let mut f = vec![G::Bytes, G::U8];
    f.extend(when(v >= 0x16, G::U32));
    f.push(G::U32);
    f.extend(when(v >= 0x12, G::U32));
    f.extend(times(7, G::U32));
    if v < 0x12 {
        f.extend([vec3(), vec3(), vec3(), G::F32]);
    } else {
        if v < 0x15 {
            f.extend([vec3(), vec3(), vec3(), vec3()]);
        } else {
            f.push(seq(times(16, G::F32)));
        }
        f.push(vec3());
    }
    f.extend([vec3(), vec3(), vec3()]);
    f.extend(times(4, G::F32));
    f.extend([G::U8, G::F32, G::F32]);
    if v >= 0x13 {
        f.extend([G::F32, G::F32]);
    }
    f.push(G::U32);
    f.extend(times(7, G::F32));
    seq(f)
}

/// `0x4d31f0`: `TANB` (`0x4cfe80` per entry), then a float (30.0 in the files read).
pub fn tanb() -> G {
    seq([G::Chunk("TANB", |v| array(tanb_entry(v))), G::F32])
}

/// `0x4cfe80` (0x50 bytes in memory): a u32 and a u16; eight u16 and twice eight bytes (version 3 reads these
/// another way, `0x4cbed0`); two u16 arrays, keys (`0x4cb460`), and a curve behind a pointer.
fn tanb_entry(v: u32) -> G {
    if v == 3 {
        return G::Unknown("TANB entry at version 3 (0x4cbed0)");
    }
    let mut f = vec![G::U32, G::U16];
    f.extend(times(8, G::U16));
    f.extend(times(16, G::U8));
    f.extend([
        array(G::U16),
        array(G::U16),
        array(seq([
            G::U32,
            G::U16,
            G::U16,
            G::U8,
            G::U8,
            G::U8,
            G::U8,
            G::U8,
        ])),
        ptr(G::Custom(ani9)),
    ]);
    seq(f)
}

/// `0x50a710`, an animation curve (`ANI9`, 0x78 bytes in memory): a fixed head (two more floats when bit 0x80 of
/// its fourth flag byte is set), five arrays, then per code of the first u16 array the values that code carries:
/// 1 and 6 a u32, 7 and 9 four u16, 8 and 10 four bytes, 11 four floats, the others none.
pub fn ani9(r: &mut Reader, cx: &Ctx) -> Result<Value> {
    let mut f = vec![G::U32];
    f.extend(times(6, G::U16));
    f.extend(times(4, G::U8));
    f.extend([G::U16, G::F32, G::F32]);
    let mut head = match seq(f).read(r, cx)? {
        Value::Seq(v) => v,
        _ => unreachable!(),
    };
    if head[10].u8().is_some_and(|b| b & 0x80 != 0) {
        head.push(G::F32.read(r, cx)?);
        head.push(G::F32.read(r, cx)?);
    }
    let arrays = seq([
        array(G::U16),
        array(G::U16),
        array(G::U16),
        array(seq([G::F32, G::F32])),
        G::Bytes,
        G::Bytes,
    ])
    .read(r, cx)?;
    let codes: Vec<u16> = arrays.fields()[0]
        .items()
        .iter()
        .filter_map(Value::u16)
        .collect();
    let mut data = Vec::new();
    for c in codes {
        let g = match c {
            1 | 6 => G::U32,
            7 | 9 => seq(times(4, G::U16)),
            8 | 10 => seq(times(4, G::U8)),
            11 => seq(times(4, G::F32)),
            _ => continue,
        };
        data.push(g.read(r, cx)?);
    }
    Ok(Value::Seq(vec![Value::Seq(head), arrays, Value::Seq(data)]))
}

/// `0x4cde00` -> `0x50b0d0`: `ALA3`, three arrays: placements (`0x50a290`), float tracks (`0x50aed0`) and curves
/// (`0x50a710`).
pub fn ala3() -> G {
    ptr(G::Chunk("ALA3", |v| {
        seq([
            array(ala3_entry(v)),
            array(seq([G::U16, array(G::F32), G::Bytes])),
            array(G::Custom(ani9)),
        ])
    }))
}

/// `0x50a290` (0xac bytes in memory): a matrix, four floats, five flags, two floats, a u16, a u32, a u16, and from
/// `ALA3` version 2 one more u16.
fn ala3_entry(v: u32) -> G {
    let mut f: Vec<G> = times(20, G::F32).collect();
    f.extend(times(5, G::U8));
    f.extend([G::F32, G::F32, G::U16, G::U32, G::U16]);
    f.extend(when(v >= 2, G::U16));
    seq(f)
}

/// `0x4cebf0`: `PORT`, then from `NU20` version 0x10 a pointer to `PINS` (`0x4d2510`: lists of u16).
pub fn port() -> G {
    seq([
        G::Chunk("PORT", |_| {
            seq([
                // 0x4cb930
                array(seq([
                    G::U32,
                    G::U16,
                    G::F32,
                    G::F32,
                    G::F32,
                    G::F32,
                    G::U16,
                    G::U16,
                    G::U8,
                    G::U32,
                ])),
                // 0x4cb680
                array(seq([G::U32, G::U32, G::U32, G::U16]
                    .into_iter()
                    .chain(times(6, G::U8)))),
                array(G::U16),
                array(seq(times(4, G::F32))),
                array(seq(times(3, G::F32))),
                array(G::U16),
            ])
        }),
        since(0x10, ptr(G::Chunk("PINS", |_| array(array(G::U16))))),
    ])
}

/// `0x4d3530`: `BSCB` (`0x4d3300`): per entry a u32 and groups (`0x4d0410`), each a u32 and its edges
/// (`0x4cbc10`: two u16 and a byte).
pub fn bscb() -> G {
    G::Chunk("BSCB", |_| {
        array(seq([
            G::U32,
            array(seq([G::U32, array(seq([G::U16, G::U16, G::U8]))])),
        ]))
    })
}

/// `0x4d35a0` -> `0x4d3250`: `IVOL` (stored `IVLO`), three arrays (`0x4d0850`, `0x4cfd70`, `0x4cfde0`).
pub fn ivol() -> G {
    ptr(G::Chunk("IVOL", |_| {
        seq([
            array(G::Unknown("IVOL entry (0x4d0850)")),
            array(G::Unknown("IVOL entry (0x4cfd70)")),
            array(G::Unknown("IVOL entry (0x4cfde0)")),
        ])
    }))
}

/// `0x48b400` (read from `NU20` version 0xe, which every scene of this game has): `IVL5` (`IVL4` entries, `ivl4`); then `0x4d40d0` (0xc8 bytes, `0x4d38f0`), from version 0xb a
/// pointer (`0x51d9c0`), from version 0x11 a byte.
pub fn ivl5() -> G {
    seq([
        G::Chunk("IVL5", |_| array(G::Chunk("IVL4", ivl4))),
        array(G::Unknown("0x4d38f0")),
        since(0xb, ptr(G::Unknown("0x51d9c0"))),
        since(0x11, G::U8),
    ])
}

/// `0x48a870`, `IVL4` at version `v`: a box (two vec3), a flag, probes (`0x476f80`: two u32 and float pairs, nine
/// vec3), u16 groups (`0x471bd0`), its own lights (from version 3 behind a `DLGT` chunk), a flag from version 4 and
/// entries of `0x487240` from version 5.
fn ivl4(v: u32) -> G {
    if v == 2 || v > 6 {
        return G::Unknown("IVL4 version 2 or above 6");
    }
    let mut f = vec![
        vec3(),
        vec3(),
        G::U8,
        array(seq([G::U32, G::F32, G::U32, G::F32]
            .into_iter()
            .chain(times(9, vec3())))),
        array(seq(times(8, G::U16))),
    ];
    f.extend(when(v > 2, G::Chunk("DLGT", |dv| array(light(dv)))));
    f.extend(when(v >= 4, G::U8));
    f.extend(when(
        v >= 5,
        array(seq([G::U32, G::F32, G::U32, G::F32, G::U32])),
    ));
    seq(f)
}

/// From `NU20` version 0xc, `META` (`0x4cf6f0`): a name per texture; from version 0x12 a pointer (`0x4e2b20`).
pub fn meta() -> G {
    seq([
        since(0xc, G::Chunk("META", |_| array(G::Bytes))),
        since(
            0x12,
            ptr(seq([
                G::U32,
                G::U32,
                G::U32,
                array(G::Unknown("0x4e1710")),
                array(G::Unknown("0x4e1fc0")),
            ])),
        ),
    ])
}
