//! The parts read after `UMTL`, apart from `DISP`: lightmaps, `CPUS`, and the chunks after `DISP` up to `META`.
//!
//! Each part starts with a chunk, so that a part not typed yet is found again by its signature and kept opaque on
//! its own. The readers are those of the game's scene reader (`0x4d7a90`), in its order. A branch never met in a
//! file yet is [`G::Unknown`].

use super::grammar::{G, array, ptr, seq, since, times};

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

/// `0x4d31f0`: `TANB` (0x50-byte entries, `0x4cfe80`), then a float (30.0 in the files read).
pub fn tanb() -> G {
    seq([
        G::Chunk("TANB", |_| array(G::Unknown("TANB entry (0x4cfe80)"))),
        G::F32,
    ])
}

/// `0x4cde00` -> `0x50b0d0`: `ALA3`, three arrays (`0x50a290`, 0xac bytes; 0x1c bytes; `0x50a710`, 0x78 bytes).
pub fn ala3() -> G {
    ptr(G::Chunk("ALA3", |_| {
        seq([
            array(G::Unknown("ALA3 entry (0x50a290)")),
            array(G::Unknown("ALA3 entry (0x50aed0)")),
            array(G::Unknown("ALA3 entry (0x50a710)")),
        ])
    }))
}

/// `0x4cebf0`: `PORT`, then from `NU20` version 0x10 a pointer read by `0x4d2510`.
pub fn port() -> G {
    seq([
        G::Chunk("PORT", |_| {
            seq([
                array(G::Unknown("PORT entry (0x4cb930)")),
                array(G::Unknown("PORT entry (0x4cb680)")),
                array(G::U16),
                array(seq(times(4, G::F32))),
                array(seq(times(3, G::F32))),
                array(G::U16),
            ])
        }),
        since(0x10, ptr(G::Unknown("0x4d2510"))),
    ])
}

/// `0x4d3530`: `BSCB` (`0x4d0410` per entry).
pub fn bscb() -> G {
    G::Chunk("BSCB", |_| array(G::Unknown("BSCB entry (0x4d0410)")))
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

/// `0x48b400`: `IVL5` (`IVL4` entries, `0x48a870`); then `0x4d40d0` (0xc8 bytes, `0x4d38f0`), from version 0xb a
/// pointer (`0x51d9c0`), from version 0x11 a byte.
pub fn ivl5() -> G {
    seq([
        G::Chunk("IVL5", |_| array(G::Unknown("IVL4 (0x48a870)"))),
        array(G::Unknown("0x4d38f0")),
        since(0xb, ptr(G::Unknown("0x51d9c0"))),
        since(0x11, G::U8),
    ])
}

/// From `NU20` version 0xc, `META` (`0x4cf6f0`): a name per texture; from version 0x12 a pointer (`0x4e2b20`).
pub fn meta() -> G {
    seq([
        since(0xc, G::Chunk("META", |_| array(G::Bytes))),
        since(0x12, ptr(G::Unknown("0x4e2b20"))),
    ])
}
