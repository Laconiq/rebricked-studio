//! The game's archives: `GAME*.DAT` (LZ2K compressed) and `PATCH.DAT` (stored files, read before them).
//!
//! An archive ends with its index; the u32 pair at offset 0 locates it. The index (version -4 in LEGO Pirates of the
//! Caribbean) holds one entry per file, a tree of names and the hash of every path, sorted: entry `i` is the file of
//! hash `i`.

pub mod lz2k;
pub mod patch;

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result, format};
use crate::layers::{self, Layer};

/// One file of an archive, as the index stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Offset of the data, shifted right by 8.
    pub offset_hi: u32,
    /// Size in the archive.
    pub packed: u32,
    /// Size once decompressed.
    pub size: u32,
    /// Flags: the low 8 bits of the offset in the top byte, 2 for LZ2K.
    pub flags: u32,
}

impl Entry {
    /// Byte offset of the data in the archive.
    pub fn offset(&self) -> u64 {
        ((self.offset_hi as u64) << 8) + (self.flags >> 24) as u64
    }

    pub fn compressed(&self) -> bool {
        self.packed != self.size
    }
}

/// A node of the name tree: a directory (`next` > 0, its last child) or a file (`-next` is its entry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    pub next: i16,
    /// The previous sibling, or the parent for a first child.
    pub previous: i16,
    /// Offset of the name in the name table, negative for none.
    pub name: i32,
}

/// The index of an archive, kept whole so that it is written back byte for byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub version: i32,
    pub entries: Vec<Entry>,
    pub nodes: Vec<Node>,
    pub names: Vec<u8>,
    pub hashes: Vec<u32>,
    /// What follows the hashes (two u32 0 in the game's archives).
    pub rest: Vec<u8>,
}

fn le32(d: &[u8], at: usize) -> Result<u32> {
    d.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .ok_or(Error::Eof(at))
}

fn le16(d: &[u8], at: usize) -> Result<i16> {
    d.get(at..at + 2)
        .map(|b| i16::from_le_bytes(b.try_into().unwrap()))
        .ok_or(Error::Eof(at))
}

impl Index {
    pub fn parse(t: &[u8]) -> Result<Index> {
        let version = le32(t, 0)? as i32;
        let n = le32(t, 4)? as usize;
        let mut q = 8;
        let mut entries = Vec::with_capacity(n);
        for _ in 0..n {
            entries.push(Entry {
                offset_hi: le32(t, q)?,
                packed: le32(t, q + 4)?,
                size: le32(t, q + 8)?,
                flags: le32(t, q + 12)?,
            });
            q += 16;
        }
        let m = le32(t, q)? as usize;
        q += 4;
        let mut nodes = Vec::with_capacity(m);
        for _ in 0..m {
            nodes.push(Node {
                next: le16(t, q)?,
                previous: le16(t, q + 2)?,
                name: le32(t, q + 4)? as i32,
            });
            q += 8;
        }
        let size = le32(t, q)? as usize;
        q += 4;
        let names = t.get(q..q + size).ok_or(Error::Eof(q))?.to_vec();
        q += size;
        let mut hashes = Vec::with_capacity(n);
        for _ in 0..n {
            hashes.push(le32(t, q)?);
            q += 4;
        }
        Ok(Index {
            version,
            entries,
            nodes,
            names,
            hashes,
            rest: t[q..].to_vec(),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut t = Vec::new();
        t.extend((self.version as u32).to_le_bytes());
        t.extend((self.entries.len() as u32).to_le_bytes());
        for e in &self.entries {
            for v in [e.offset_hi, e.packed, e.size, e.flags] {
                t.extend(v.to_le_bytes());
            }
        }
        t.extend((self.nodes.len() as u32).to_le_bytes());
        for n in &self.nodes {
            t.extend(n.next.to_le_bytes());
            t.extend(n.previous.to_le_bytes());
            t.extend(n.name.to_le_bytes());
        }
        t.extend((self.names.len() as u32).to_le_bytes());
        t.extend(&self.names);
        for h in &self.hashes {
            t.extend(h.to_le_bytes());
        }
        t.extend(&self.rest);
        t
    }

    fn name(&self, at: i32) -> Result<String> {
        if at < 0 {
            return Ok(String::new());
        }
        let s = &self.names[at as usize..];
        let end = s
            .iter()
            .position(|&c| c == 0)
            .ok_or(Error::Eof(at as usize))?;
        Ok(latin1(&s[..end]))
    }

    /// Every file: its path (lower case, `/` separated, as stored) and its entry number.
    pub fn files(&self) -> Result<Vec<(String, usize)>> {
        let mut parent: Vec<String> = Vec::with_capacity(self.nodes.len());
        let mut full = String::new();
        let mut out = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            let name = self.name(n.name)?;
            if n.previous != 0 {
                full = parent
                    .get(n.previous as usize)
                    .cloned()
                    .ok_or_else(|| Error::Invalid(format!("node {i} names a later sibling")))?;
            }
            parent.push(full.clone());
            if n.next > 0 {
                if !name.is_empty() {
                    full.push_str(&name);
                    full.push('/');
                }
            } else {
                let e = (-(n.next as i32)) as usize;
                if e >= self.entries.len() {
                    return format(
                        i,
                        format!("node {i} names entry {e} of {}", self.entries.len()),
                    );
                }
                out.push((format!("{full}{name}"), e));
            }
        }
        Ok(out)
    }
}

/// Where the index of an archive starts and how long it is (the u32 pair at offset 0).
pub fn index_location(head: [u8; 8]) -> (u64, usize) {
    let o = u32::from_le_bytes(head[..4].try_into().unwrap());
    let z = u32::from_le_bytes(head[4..].try_into().unwrap());
    let o = if o >> 31 != 0 {
        (((o ^ 0xffff_ffff) as u64) << 8) + 256
    } else {
        o as u64
    };
    (o, z as usize)
}

/// Reads `buf.len()` bytes at `offset` without moving a shared cursor, so that threads can share the file.
pub fn read_at(f: &File, offset: u64, buf: &mut [u8]) -> Result<()> {
    let mut done = 0;
    while done < buf.len() {
        #[cfg(windows)]
        let n =
            std::os::windows::fs::FileExt::seek_read(f, &mut buf[done..], offset + done as u64)?;
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(f, &mut buf[done..], offset + done as u64)?;
        if n == 0 {
            return Err(Error::Eof((offset as usize) + done));
        }
        done += n;
    }
    Ok(())
}

/// One archive file on disk and its index.
pub struct Archive {
    pub path: PathBuf,
    file: File,
    pub index: Index,
    /// Bytes of the index as read, to check that [`Index::to_bytes`] gives them back.
    pub index_bytes: Vec<u8>,
}

impl Archive {
    pub fn open(path: impl AsRef<Path>) -> Result<Archive> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        let mut head = [0; 8];
        read_at(&file, 0, &mut head)?;
        let (at, size) = index_location(head);
        let mut index_bytes = vec![0; size];
        read_at(&file, at, &mut index_bytes)?;
        let index = Index::parse(&index_bytes)?;
        Ok(Archive {
            path,
            file,
            index,
            index_bytes,
        })
    }

    /// The stored bytes of an entry (compressed or not).
    pub fn raw(&self, entry: usize) -> Result<Vec<u8>> {
        let e = &self.index.entries[entry];
        let mut buf = vec![0; e.packed as usize];
        read_at(&self.file, e.offset(), &mut buf)?;
        Ok(buf)
    }

    /// The content of an entry, decompressed.
    pub fn read(&self, entry: usize) -> Result<Vec<u8>> {
        let e = self.index.entries[entry];
        let raw = self.raw(entry)?;
        if e.compressed() {
            lz2k::decompress(&raw, e.size as usize)
        } else {
            Ok(raw)
        }
    }
}

/// The archives of an installed game, and where each path is found.
pub struct Game {
    pub layer: &'static dyn Layer,
    pub archives: Vec<Archive>,
    /// Path -> (archive, entry). A path found in several archives keeps the last one, by file name order.
    pub files: BTreeMap<String, (usize, usize)>,
}

impl Game {
    /// Opens every `GAME*.DAT` of a game folder. The layer is the one named, or found from the index version.
    pub fn open(dir: impl AsRef<Path>, layer: Option<&'static dyn Layer>) -> Result<Game> {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(dir.as_ref())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                let n = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_uppercase())
                    .unwrap_or_default();
                n.starts_with("GAME") && n.ends_with(".DAT")
            })
            .collect();
        paths.sort();
        if paths.is_empty() {
            return Err(Error::Invalid(format!(
                "no GAME*.DAT in {}",
                dir.as_ref().display()
            )));
        }
        let archives = paths
            .iter()
            .map(Archive::open)
            .collect::<Result<Vec<_>>>()?;
        let layer = match layer {
            Some(l) => l,
            None => layers::for_archive(archives[0].index.version).ok_or_else(|| {
                Error::Invalid(format!(
                    "no layer for index version {}",
                    archives[0].index.version
                ))
            })?,
        };
        let mut files = BTreeMap::new();
        for (a, archive) in archives.iter().enumerate() {
            for (path, e) in archive.index.files()? {
                files.insert(path, (a, e));
            }
        }
        Ok(Game {
            layer,
            archives,
            files,
        })
    }

    /// Decompressed content of a file, by its path (case and separators ignored).
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let key = normalize(path);
        let &(a, e) = self
            .files
            .get(&key)
            .ok_or_else(|| Error::Invalid(format!("no {path} in the archives")))?;
        self.archives[a].read(e)
    }
}

/// An archive path as the index stores it: lower case, `/` separated.
pub fn normalize(path: &str) -> String {
    path.replace('\\', "/")
        .chars()
        .map(latin1_lower_char)
        .collect()
}

pub(crate) fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

fn latin1_lower_char(c: char) -> char {
    match c as u32 {
        0x41..=0x5a | 0xc0..=0xd6 | 0xd8..=0xde => char::from_u32(c as u32 + 0x20).unwrap(),
        _ => c,
    }
}

/// The bytes of a latin-1 path in upper case, as Python's `str.upper` gives them for latin-1 letters.
pub(crate) fn latin1_upper(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c as u32 {
            0x61..=0x7a | 0xe0..=0xf6 | 0xf8..=0xfe => (c as u32 - 0x20) as u8,
            v => v as u8,
        })
        .collect()
}

pub(crate) fn latin1_lower(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| latin1_lower_char(c) as u32 as u8)
        .collect()
}
