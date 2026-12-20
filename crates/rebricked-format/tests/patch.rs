//! PATCH.DAT against the mod's `tools/patchdat.py`: `data/patch_synthetic.bin` was written by its `build` from the
//! files below (synthetic content, nothing from a game).

use std::collections::BTreeMap;

use rebricked_format::archive::patch;
use rebricked_format::layers::Potc;

const GOLDEN: &[u8] = include_bytes!("data/patch_synthetic.bin");

fn files() -> BTreeMap<String, Vec<u8>> {
    let mut f = BTreeMap::new();
    f.insert("levels/hub/hub_a_nxg.gsc".into(), b"scene bytes".repeat(3));
    f.insert("levels/hub/hub_b_nxg.gsc".into(), (0..37).collect());
    f.insert(
        "Levels/Hub/Extra/Notes.TXT".into(),
        b"upper case path\n".to_vec(),
    );
    f.insert("stuff/text/english.txt".into(), vec![]);
    f.insert("top.bin".into(), vec![1, 2, 3]);
    f.insert("chars/minifigs/jack\\hat.gsc".into(), b"backslash".to_vec());
    f
}

#[test]
fn build_matches_python() {
    assert_eq!(patch::build(&Potc, &files()).unwrap(), GOLDEN);
}

#[test]
fn read_then_build_gives_the_same_archive() {
    let back = patch::read(GOLDEN).unwrap();
    assert_eq!(
        back.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "chars/minifigs/jack/hat.gsc",
            "levels/hub/extra/notes.txt",
            "levels/hub/hub_a_nxg.gsc",
            "levels/hub/hub_b_nxg.gsc",
            "stuff/text/english.txt",
            "top.bin"
        ]
    );
    assert_eq!(back["top.bin"], [1, 2, 3]);
    assert_eq!(patch::build(&Potc, &back).unwrap(), GOLDEN);
}

#[test]
fn path_hash_ignores_case_and_separators() {
    use rebricked_format::layers::Layer;
    assert_eq!(
        Potc.path_hash("levels/a/b.gsc"),
        Potc.path_hash("LEVELS\\A\\B.GSC")
    );
    assert_ne!(
        Potc.path_hash("levels/a/b.gsc"),
        Potc.path_hash("levels/a/c.gsc")
    );
}
