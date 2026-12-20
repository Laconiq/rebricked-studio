//! Both sides of the game's serializer: big-endian values, and the u32 header shared by arrays and pointers.
//!
//! The header (`0x4cc6d0`): 0 is an empty array or a null pointer; top bits `00` a new array of that many items (a
//! pointer is an array of 1), registered in the object table before its items are read; `11` or `01` a reference to
//! an object already read, followed by a u32 count; `10` a reference with a count of 1.

use crate::error::{Error, Result, format};

/// The header before an array or a pointer, kept in the form it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    Null,
    New(u32),
    /// `raw`: the u32 as stored (top bits and id + 1); `count`: the u32 after it, absent for the `10` form.
    Ref {
        raw: u32,
        count: Option<u32>,
    },
}

impl Header {
    /// The id named by a reference (ids from 0, the value minus 1).
    pub fn id(raw: u32) -> u32 {
        (raw & 0x3fff_ffff).wrapping_sub(1)
    }

    /// A reference to `id` as the game writes one: `0xc0000000 | (id + 1)`, then the count.
    pub fn reference(id: u32, count: u32) -> Header {
        Header::Ref {
            raw: 0xc000_0000 | (id + 1),
            count: Some(count),
        }
    }
}

pub struct Reader<'a> {
    pub d: &'a [u8],
    pub p: usize,
    /// Objects registered so far, counted from where this reader started.
    pub objects: u32,
}

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8], p: usize) -> Self {
        Reader { d, p, objects: 0 }
    }

    pub fn raw(&mut self, n: usize) -> Result<&'a [u8]> {
        let v = self.d.get(self.p..self.p + n).ok_or(Error::Eof(self.p))?;
        self.p += n;
        Ok(v)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.raw(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.raw(2)?.try_into().unwrap()))
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.raw(4)?.try_into().unwrap()))
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub fn f32s<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut v = [0.0; N];
        for x in &mut v {
            *x = self.f32()?;
        }
        Ok(v)
    }

    pub fn u32s<const N: usize>(&mut self) -> Result<[u32; N]> {
        let mut v = [0; N];
        for x in &mut v {
            *x = self.u32()?;
        }
        Ok(v)
    }

    /// A chunk tag (stored backwards: `HSEM` for `MESH`) and its version.
    pub fn chunk(&mut self, tag: &str) -> Result<u32> {
        let at = self.p;
        let t = self.raw(4)?;
        if t.iter().rev().ne(tag.as_bytes().iter()) {
            return format(
                at,
                format!("expected {tag}, found {:?}", String::from_utf8_lossy(t)),
            );
        }
        self.u32()
    }

    pub fn header(&mut self) -> Result<Header> {
        let h = self.u32()?;
        Ok(match h >> 30 {
            _ if h == 0 => Header::Null,
            0 => Header::New(h),
            2 => Header::Ref {
                raw: h,
                count: None,
            },
            _ => Header::Ref {
                raw: h,
                count: Some(self.u32()?),
            },
        })
    }

    pub fn register(&mut self) -> u32 {
        self.objects += 1;
        self.objects - 1
    }

    /// An array with no reference allowed: its items, empty for a null header.
    pub fn array<T>(&mut self, mut item: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let at = self.p;
        match self.header()? {
            Header::Null => Ok(Vec::new()),
            Header::New(n) => {
                self.register();
                if n as usize > self.d.len() - self.p {
                    return format(at, format!("array of {n} items"));
                }
                (0..n).map(|_| item(self)).collect()
            }
            Header::Ref { .. } => format(at, "a reference where an array was expected"),
        }
    }

    /// A pointer with no reference allowed.
    pub fn pointer<T>(&mut self, item: impl FnOnce(&mut Self) -> Result<T>) -> Result<Option<T>> {
        let at = self.p;
        match self.header()? {
            Header::Null => Ok(None),
            Header::New(1) => {
                self.register();
                item(self).map(Some)
            }
            h => format(at, format!("unexpected pointer header {h:?}")),
        }
    }

    /// `0x4cc8e0`: an array of bytes (strings and names keep their terminating zero).
    pub fn bytes(&mut self) -> Result<Vec<u8>> {
        let at = self.p;
        match self.header()? {
            Header::Null => Ok(Vec::new()),
            Header::New(n) => {
                self.register();
                Ok(self.raw(n as usize)?.to_vec())
            }
            Header::Ref { .. } => format(at, "a reference where bytes were expected"),
        }
    }
}

#[derive(Default)]
pub struct Writer {
    pub b: Vec<u8>,
    pub objects: u32,
}

impl Writer {
    pub fn new(first_id: u32) -> Self {
        Writer {
            b: Vec::new(),
            objects: first_id,
        }
    }

    pub fn raw(&mut self, v: &[u8]) {
        self.b.extend_from_slice(v);
    }

    pub fn u8(&mut self, v: u8) {
        self.b.push(v);
    }

    pub fn u16(&mut self, v: u16) {
        self.raw(&v.to_be_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.raw(&v.to_be_bytes());
    }

    pub fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }

    pub fn f32s(&mut self, v: &[f32]) {
        for &x in v {
            self.f32(x);
        }
    }

    pub fn u32s(&mut self, v: &[u32]) {
        for &x in v {
            self.u32(x);
        }
    }

    pub fn chunk(&mut self, tag: &str, version: u32) {
        let t: Vec<u8> = tag.bytes().rev().collect();
        self.raw(&t);
        self.u32(version);
    }

    pub fn header(&mut self, h: Header) {
        match h {
            Header::Null => self.u32(0),
            Header::New(n) => self.u32(n),
            Header::Ref { raw, count } => {
                self.u32(raw);
                if let Some(c) = count {
                    self.u32(c);
                }
            }
        }
    }

    /// The header of a new array of `count` items: the id it takes, or `None` when empty.
    pub fn new_object(&mut self, count: usize) -> Option<u32> {
        self.u32(count as u32);
        if count == 0 {
            return None;
        }
        self.objects += 1;
        Some(self.objects - 1)
    }

    pub fn array<T>(&mut self, items: &[T], mut item: impl FnMut(&mut Self, &T)) {
        if self.new_object(items.len()).is_some() {
            for x in items {
                item(self, x);
            }
        }
    }

    pub fn pointer<T>(&mut self, v: &Option<T>, item: impl FnOnce(&mut Self, &T)) {
        match v {
            None => self.u32(0),
            Some(x) => {
                self.new_object(1);
                item(self, x);
            }
        }
    }

    pub fn bytes(&mut self, v: &[u8]) {
        self.new_object(v.len());
        self.raw(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_forms() {
        for h in [
            Header::Null,
            Header::New(3),
            Header::Ref {
                raw: 0x8000_0005,
                count: None,
            },
            Header::Ref {
                raw: 0xc000_0005,
                count: Some(1),
            },
            Header::Ref {
                raw: 0x4000_0005,
                count: Some(7),
            },
        ] {
            let mut w = Writer::new(0);
            w.header(h);
            let mut r = Reader::new(&w.b, 0);
            assert_eq!(r.header().unwrap(), h);
            assert_eq!(r.p, w.b.len());
        }
        assert_eq!(Header::id(0xc000_0005), 4);
        assert_eq!(
            Header::reference(4, 1),
            Header::Ref {
                raw: 0xc000_0005,
                count: Some(1)
            }
        );
    }

    #[test]
    fn arrays_register_before_items() {
        let mut w = Writer::new(10);
        w.array(&[vec![1u8], vec![], vec![2, 3]], |w, b| w.bytes(b));
        assert_eq!(w.objects, 13); // the array and the two non-empty byte arrays
        let mut r = Reader::new(&w.b, 0);
        let v = r.array(|r| r.bytes()).unwrap();
        assert_eq!(v, vec![vec![1], vec![], vec![2, 3]]);
        assert_eq!(r.objects, 3);
    }

    #[test]
    fn chunk_tag_backwards() {
        let mut w = Writer::new(0);
        w.chunk("MESH", 0x2f);
        assert_eq!(&w.b[..4], b"HSEM");
        assert_eq!(Reader::new(&w.b, 0).chunk("MESH").unwrap(), 0x2f);
        assert!(Reader::new(&w.b, 0).chunk("UMTL").is_err());
    }
}
