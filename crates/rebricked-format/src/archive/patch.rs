//! `PATCH.DAT`: an archive of stored files that the game reads before its `GAME*.DAT` (`upd:\PATCH.DAT`, then
//! `PATCH0.DAT`, `PATCH1.DAT`...). Written byte for byte as the mod's `tools/patchdat.py`: files sorted by path hash,
//! each aligned on 16 bytes, then the index.

use std::collections::{BTreeMap, HashMap};

use super::{Index, Node, index_location, latin1_lower};
use crate::error::{Error, Result};
use crate::layers::Layer;

/// Builds a patch archive from `{archive path: content}`.
pub fn build(layer: &dyn Layer, files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>> {
    let mut order: Vec<(&String, u32)> = files.keys().map(|p| (p, layer.path_hash(p))).collect();
    order.sort_by_key(|&(_, h)| h);
    if order.windows(2).any(|w| w[0].1 == w[1].1) {
        return Err(Error::Invalid("two paths share a hash".into()));
    }
    let mut data = vec![0u8; 8];
    let mut entries = Vec::new();
    for (p, _) in &order {
        pad16(&mut data);
        let at = data.len();
        let content = &files[*p];
        data.extend_from_slice(content);
        let size = content.len() as u32;
        entries.push(super::Entry {
            offset_hi: (at >> 8) as u32,
            packed: size,
            size,
            flags: ((at & 0xff) as u32) << 24,
        });
    }
    // Name tree: a directory's first child follows it, the others point to their previous sibling; directories end
    // up pointing to their last child, files to minus their entry.
    let mut names = vec![0u8];
    let mut nodes: Vec<[i32; 3]> = vec![[0, 0, 0]];
    let mut last: Vec<(usize, usize)> = vec![(0, 0)]; // parent -> last child, in insertion order of the parents
    let mut last_of: HashMap<usize, usize> = HashMap::from([(0, 0)]);
    let mut dirs: HashMap<Vec<Vec<u8>>, usize> = HashMap::new();
    let mut add =
        |parent: usize, next: i32, name: &[u8], nodes: &mut Vec<[i32; 3]>, names: &mut Vec<u8>| {
            let at = names.len() as i32;
            names.extend_from_slice(name);
            names.push(0);
            let previous = *last_of.get(&parent).unwrap_or(&0) as i32;
            nodes.push([next, previous, at]);
            let i = nodes.len() - 1;
            if last_of.insert(parent, i).is_none() {
                last.push((parent, i));
            }
            i
        };
    for (e, (p, _)) in order.iter().enumerate() {
        let lower = latin1_lower(&p.replace('\\', "/"));
        let parts: Vec<Vec<u8>> = lower.split(|&c| c == b'/').map(|s| s.to_vec()).collect();
        let mut parent = 0;
        for k in 1..parts.len() {
            let key = parts[..k].to_vec();
            parent = match dirs.get(&key) {
                Some(&i) => i,
                None => {
                    let i = add(parent, 0, &parts[k - 1], &mut nodes, &mut names);
                    dirs.insert(key, i);
                    i
                }
            };
        }
        add(
            parent,
            -(e as i32),
            &parts[parts.len() - 1],
            &mut nodes,
            &mut names,
        );
    }
    for (parent, _) in &last {
        nodes[*parent][0] = last_of[parent] as i32;
    }
    let to16 = |v: i32| -> Result<i16> {
        i16::try_from(v).map_err(|_| Error::Invalid("too many files for a patch".into()))
    };
    let index = Index {
        version: layer.archive_index_version(),
        hashes: order.iter().map(|&(_, h)| h).collect(),
        entries,
        nodes: nodes
            .iter()
            .map(|n| {
                Ok(Node {
                    next: to16(n[0])?,
                    previous: to16(n[1])?,
                    name: n[2],
                })
            })
            .collect::<Result<_>>()?,
        names,
        rest: vec![0; 8],
    };
    let t = index.to_bytes();
    pad16(&mut data);
    let at = data.len() as u32;
    data[..4].copy_from_slice(&at.to_le_bytes());
    data[4..8].copy_from_slice(&(t.len() as u32).to_le_bytes());
    data.extend(t);
    Ok(data)
}

fn pad16(d: &mut Vec<u8>) {
    while d.len() % 16 != 0 {
        d.push(0);
    }
}

/// `{archive path: content}` of a patch archive (stored files only), to build a patch on top of an existing one.
pub fn read(data: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let head: [u8; 8] = data.get(..8).ok_or(Error::Eof(0))?.try_into().unwrap();
    let (at, size) = index_location(head);
    let t = data
        .get(at as usize..at as usize + size)
        .ok_or(Error::Eof(at as usize))?;
    let index = Index::parse(t)?;
    let mut out = BTreeMap::new();
    for (path, e) in index.files()? {
        let entry = index.entries[e];
        if entry.compressed() {
            return Err(Error::Invalid(format!(
                "{path} is compressed in a patch archive"
            )));
        }
        let start = entry.offset() as usize;
        let bytes = data
            .get(start..start + entry.size as usize)
            .ok_or(Error::Eof(start))?;
        out.insert(path, bytes.to_vec());
    }
    Ok(out)
}
