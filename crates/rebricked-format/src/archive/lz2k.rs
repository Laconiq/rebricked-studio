//! Decompression of the LZ2K blocks of `GAME*.DAT`: a stream of blocks, each `LZ2K`, its size and its packed size,
//! stored as is when the two sizes are equal. A packed block is a run of groups, each with its own canonical Huffman
//! tables for literals and lengths, and for distances. Reference: the mod's `tools/lz2k.py`.

use crate::error::{Error, Result, format};

struct Bits<'a> {
    data: &'a [u8],
    /// Position in bits.
    pos: usize,
}

impl Bits<'_> {
    fn len(&self) -> usize {
        self.data.len() * 8
    }

    /// The next `n` bits (at most 32), most significant first, zeros past the end.
    fn peek(&self, n: u32) -> u32 {
        let mut v: u64 = 0;
        let byte = self.pos / 8;
        for i in 0..5 {
            v = (v << 8) | *self.data.get(byte + i).unwrap_or(&0) as u64;
        }
        let shift = 40 - (self.pos % 8) as u32 - n;
        ((v >> shift) & ((1u64 << n) - 1)) as u32
    }

    fn take(&mut self, n: u32) -> Result<u32> {
        if n == 0 {
            return Ok(0);
        }
        if self.pos + n as usize > self.len() {
            return format(self.pos / 8, "truncated LZ2K stream");
        }
        let v = self.peek(n);
        self.pos += n as usize;
        Ok(v)
    }
}

/// A canonical Huffman table: a constant, or a lookup on `longest` bits giving (symbol, length).
enum Table {
    Constant(u32),
    Lookup { longest: u32, slots: Vec<(u16, u8)> },
}

impl Table {
    fn read(&self, bits: &mut Bits) -> Result<u32> {
        match self {
            Table::Constant(v) => Ok(*v),
            Table::Lookup { longest, slots } => {
                let (symbol, size) = slots[bits.peek(*longest) as usize];
                if size == 0 {
                    return format(bits.pos / 8, "invalid LZ2K symbol");
                }
                bits.take(size as u32)?;
                Ok(symbol as u32)
            }
        }
    }

    /// Reads a table: `width` bits of symbol count, then the code length of each symbol, coded directly or through
    /// `lengths` (itself a table, with runs of zeros).
    fn parse(bits: &mut Bits, width: u32, special: bool, lengths: Option<&Table>) -> Result<Table> {
        let count = bits.take(width)? as usize;
        if count == 0 {
            return Ok(Table::Constant(bits.take(width)?));
        }
        let mut sizes: Vec<u8> = Vec::with_capacity(count);
        while sizes.len() < count {
            if let Some(lengths) = lengths {
                let token = lengths.read(bits)?;
                if token < 3 {
                    let zeros =
                        [1, 3, 20][token as usize] + bits.take([0, 4, 9][token as usize])? as usize;
                    sizes.extend(std::iter::repeat_n(0, zeros));
                } else {
                    sizes.push((token - 2) as u8);
                }
            } else {
                let mut size = bits.take(3)?;
                if size == 7 {
                    while bits.take(1)? == 1 {
                        size += 1;
                    }
                }
                sizes.push(size.min(255) as u8);
                if special && sizes.len() == 3 {
                    let zeros = bits.take(2)? as usize;
                    sizes.extend(std::iter::repeat_n(0, zeros));
                }
            }
        }
        let longest = *sizes.iter().max().unwrap() as u32;
        if longest > 16 {
            return format(bits.pos / 8, "LZ2K code too long");
        }
        let mut slots = vec![(0u16, 0u8); 1 << longest];
        let mut code: u32 = 0;
        for size in 1..=longest {
            code <<= 1;
            for (symbol, &length) in sizes.iter().enumerate() {
                if length as u32 == size {
                    let span = 1usize << (longest - size);
                    let start = (code as usize) << (longest - size);
                    if start + span > slots.len() {
                        return format(bits.pos / 8, "invalid LZ2K table");
                    }
                    slots[start..start + span].fill((symbol as u16, size as u8));
                    code += 1;
                }
            }
        }
        if code != 1 << longest {
            return format(bits.pos / 8, "invalid LZ2K table");
        }
        Ok(Table::Lookup { longest, slots })
    }
}

fn block(data: &[u8], size: usize, out: &mut Vec<u8>) -> Result<()> {
    let mut bits = Bits { data, pos: 0 };
    let start = out.len();
    while out.len() - start < size {
        let count = bits.take(16)?;
        if count == 0 {
            return format(bits.pos / 8, "empty LZ2K block");
        }
        let lengths = Table::parse(&mut bits, 5, true, None)?;
        let symbols = Table::parse(&mut bits, 9, false, Some(&lengths))?;
        let offsets = Table::parse(&mut bits, 4, false, None)?;
        for _ in 0..count {
            let value = symbols.read(&mut bits)?;
            if value < 256 {
                out.push(value as u8);
            } else {
                let n = offsets.read(&mut bits)?;
                let distance = 1 + if n > 0 {
                    (1usize << (n - 1)) + bits.take(n - 1)? as usize
                } else {
                    0
                };
                for _ in 0..value - 253 {
                    let len = out.len() - start;
                    let b = if distance <= len {
                        out[out.len() - distance]
                    } else {
                        0
                    };
                    out.push(b);
                }
            }
            if out.len() - start > size {
                return format(bits.pos / 8, "LZ2K block overflow");
            }
        }
    }
    Ok(())
}

/// The content of an LZ2K stream of `expected` bytes.
pub fn decompress(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut pos = 0;
    let mut out = Vec::with_capacity(expected);
    while pos < data.len() {
        let head = data.get(pos..pos + 12).ok_or(Error::Eof(pos))?;
        let size = u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
        let packed = u32::from_le_bytes(head[8..12].try_into().unwrap()) as usize;
        pos += 12;
        if &head[..4] != b"LZ2K" || pos + packed > data.len() || size > expected - out.len() {
            return format(pos - 12, "invalid LZ2K header");
        }
        let chunk = &data[pos..pos + packed];
        if packed == size {
            out.extend_from_slice(chunk);
        } else {
            block(chunk, size, &mut out)?;
        }
        pos += packed;
    }
    if out.len() != expected {
        return format(pos, format!("LZ2K gave {} bytes for {expected}", out.len()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes bits most significant first, to build packed blocks by hand.
    struct Out {
        bits: Vec<bool>,
    }

    impl Out {
        fn put(&mut self, v: u32, n: u32) {
            for i in (0..n).rev() {
                self.bits.push((v >> i) & 1 == 1);
            }
        }
        fn bytes(&self) -> Vec<u8> {
            self.bits
                .chunks(8)
                .map(|c| {
                    c.iter()
                        .enumerate()
                        .fold(0u8, |b, (i, &x)| b | ((x as u8) << (7 - i)))
                })
                .collect()
        }
    }

    fn stream(blocks: &[(usize, Vec<u8>)]) -> Vec<u8> {
        let mut d = Vec::new();
        for (size, packed) in blocks {
            d.extend(b"LZ2K");
            d.extend((*size as u32).to_le_bytes());
            d.extend((packed.len() as u32).to_le_bytes());
            d.extend(packed);
        }
        d
    }

    #[test]
    fn stored_blocks() {
        let d = stream(&[(3, b"abc".to_vec()), (2, b"de".to_vec())]);
        assert_eq!(decompress(&d, 5).unwrap(), b"abcde");
        assert!(decompress(&d, 6).is_err());
    }

    /// One group, the symbol table a constant: a literal repeated `count` times.
    #[test]
    fn constant_literal() {
        let mut o = Out { bits: vec![] };
        o.put(4, 16); // four symbols
        o.put(0, 5); // lengths table: constant
        o.put(0, 5);
        o.put(0, 9); // symbol table: constant 'x'
        o.put(b'x' as u32, 9);
        o.put(0, 4); // offset table: constant 0
        o.put(0, 4);
        let d = stream(&[(4, o.bytes())]);
        assert_eq!(decompress(&d, 4).unwrap(), b"xxxx");
    }

    /// Two literals then a copy of 3 bytes at distance 3, through real Huffman tables. The distance reaches one byte
    /// before the start of the block, which reads as 0.
    #[test]
    fn huffman_and_copy() {
        let mut o = Out { bits: vec![] };
        o.put(3, 16); // three symbols: 'a', 'b', a copy
        // length table, 5 entries: token 0 on 1 bit, tokens 3 and 4 on 2 bits (codes 0, 10, 11)
        o.put(5, 5);
        o.put(1, 3);
        o.put(0, 3);
        o.put(0, 3);
        o.put(0, 2); // no extra zeros after the third
        o.put(2, 3);
        o.put(2, 3);
        // symbol table, 257 entries: token 0 is one zero, token 3 a length of 1, token 4 a length of 2
        o.put(257, 9);
        for _ in 0..97 {
            o.put(0, 1);
        }
        o.put(0b11, 2); // 'a': length 2
        o.put(0b11, 2); // 'b': length 2
        for _ in 99..256 {
            o.put(0, 1);
        }
        o.put(0b10, 2); // 256 (a copy of 3): length 1. Codes: 256 -> 0, 'a' -> 10, 'b' -> 11
        o.put(0, 4); // distance table: the constant 2
        o.put(2, 4);
        o.put(0b10, 2); // 'a'
        o.put(0b11, 2); // 'b'
        o.put(0, 1); // copy of 3
        o.put(0, 1); // distance 1 + (1 << 1) + 0 = 3
        let d = stream(&[(5, o.bytes())]);
        // distance 3 from "ab": the byte before the start is 0, then 'a', 'b'
        assert_eq!(decompress(&d, 5).unwrap(), b"ab\0ab");
    }
}
