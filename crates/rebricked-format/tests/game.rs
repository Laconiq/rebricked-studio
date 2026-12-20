//! Tests on the installed game. They read the folder of LEGO Pirates of the Caribbean given by `REBRICKED_POTC` and are
//! skipped without it: no file of the game is ever stored in this repository.

use std::path::PathBuf;

use rayon::prelude::*;
use rebricked_format::archive::Game;
use rebricked_format::layers::Potc;
use rebricked_format::nu20::umtl::Value;
use rebricked_format::nu20::{Scene, Segment};

fn game() -> Option<Game> {
    let Some(dir) = std::env::var_os("REBRICKED_POTC").map(PathBuf::from) else {
        eprintln!("REBRICKED_POTC is not set: test skipped");
        return None;
    };
    Some(Game::open(dir, Some(&Potc)).expect("open the game's archives"))
}

const TORCH: &str = "levels/compassicons/icon_torch_nxg.gsc";

#[test]
fn every_archive_index_round_trips() {
    let Some(game) = game() else { return };
    assert!(!game.archives.is_empty());
    for a in &game.archives {
        assert_eq!(a.index.to_bytes(), a.index_bytes, "{}", a.path.display());
        assert_eq!(a.index.hashes.len(), a.index.entries.len());
    }
}

#[test]
fn every_file_decompresses() {
    let Some(game) = game() else { return };
    let failures: Vec<String> = game
        .archives
        .iter()
        .flat_map(|a| (0..a.index.entries.len()).map(move |e| (a, e)))
        .par_bridge()
        .filter_map(|(a, e)| {
            let r = a.read(e);
            match r {
                Ok(d) if d.len() == a.index.entries[e].size as usize => None,
                Ok(d) => Some(format!("{} entry {e}: {} bytes", a.path.display(), d.len())),
                Err(err) => Some(format!("{} entry {e}: {err}", a.path.display())),
            }
        })
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Every scene reads and writes back the same bytes, and every part of it is typed: no opaque segment is left.
#[test]
fn every_scene_round_trips() {
    let Some(game) = game() else { return };
    let scenes: Vec<_> = game.files.keys().filter(|p| p.ends_with(".gsc")).collect();
    assert!(scenes.len() > 2000);
    let failures: Vec<String> = scenes
        .par_iter()
        .filter_map(|p| {
            let data = game.read(p).ok()?;
            match Scene::parse(&data, Some(&Potc)) {
                Err(e) => Some(format!("{p}: {e}")),
                Ok(s) if s.to_bytes() != data => Some(format!("{p}: different bytes")),
                Ok(s) => s.segments.iter().find_map(|x| match x {
                    Segment::Opaque { reason, .. } => Some(format!("{p}: opaque, {reason}")),
                    _ => None,
                }),
            }
        })
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn torch_icon_is_fully_typed() {
    let Some(game) = game() else { return };
    let data = game.read(TORCH).unwrap();
    let s = Scene::parse(&data, None).unwrap();
    assert_eq!(s.to_bytes(), data);
    let mesh = s.mesh().unwrap();
    assert_eq!(
        (
            mesh.draws.len(),
            mesh.vertex_buffers.len(),
            mesh.index_buffers.len()
        ),
        (2, 2, 1)
    );
    assert!(s.mesh_counted);
    assert_eq!(mesh.first_id, 10);
    assert_eq!(s.materials().unwrap().materials.len(), 1);
    assert_eq!(s.textures().unwrap().entries.len(), 1);
    assert_eq!(s.images.dds.len(), 1);
    // the second draw references the first draw's index buffer
    assert_eq!(mesh.draws[1].ib.unwrap().index, 0);
    // every part typed, and as many objects as the game's reader registers (tools/re/emu.py: 48)
    assert!(
        s.segments
            .iter()
            .all(|x| !matches!(x, Segment::Opaque { .. }))
    );
    let objects: u32 = s.info.iter().map(|i| i.objects.unwrap()).sum();
    assert_eq!(objects, 48);
}

/// Whole levels typed from end to end, with as many objects as the game's reader registers (`tools/re/emu.py`).
#[test]
fn levels_are_fully_typed() {
    let Some(game) = game() else { return };
    for (path, objects) in [
        ("levels/hub/hub_a/hub_a_nxg.gsc", 6136),
        (
            "levels/1-theblackpearl/1-1portroyal/1-1portroyal_a/1-1portroyal_a_nxg.gsc",
            5084,
        ),
    ] {
        let data = game.read(path).unwrap();
        let s = Scene::parse(&data, None).unwrap();
        assert!(
            s.segments
                .iter()
                .all(|x| !matches!(x, Segment::Opaque { .. })),
            "{path}"
        );
        let n: u32 = s.info.iter().map(|i| i.objects.unwrap()).sum();
        assert_eq!(n, objects, "{path}");
        assert_eq!(s.to_bytes(), data, "{path}");
    }
}

#[test]
fn torch_icon_colour_change_is_kept() {
    let Some(game) = game() else { return };
    let data = game.read(TORCH).unwrap();
    let mut s = Scene::parse(&data, None).unwrap();
    let m = &mut s.materials_mut().unwrap().materials[0];
    let Some(Value::U32(c)) = m.get_mut("colour") else {
        panic!("no colour")
    };
    c[0] = 0xffff0000;
    let out = s.to_bytes();
    assert_eq!(out.len(), data.len());
    assert_eq!(out.iter().zip(&data).filter(|(a, b)| a != b).count(), 2); // ffffffff -> ffff0000
    let back = Scene::parse(&out, None).unwrap();
    assert_eq!(
        back.materials().unwrap().materials[0].u32("colour"),
        Some(0xffff0000)
    );
    for (a, b) in back.segments.iter().zip(&s.segments) {
        if !matches!(a, Segment::Materials(_)) {
            assert_eq!(a, b);
        }
    }
}
