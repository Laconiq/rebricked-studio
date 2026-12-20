//! `rebricked`: inspect, extract, check and patch the files of a TT Games LEGO title.

mod update;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use rayon::prelude::*;
use rebricked_format::archive::{Archive, Game, patch};
use rebricked_format::layers::{self, Layer};
use rebricked_format::nu20::umtl::Value;
use rebricked_format::nu20::{Scene, Segment};
use regex::Regex;

#[derive(Parser)]
#[command(
    name = "rebricked",
    version,
    about = "Rebricked Studio: the files of the TT Games LEGO titles"
)]
struct Cli {
    /// Title layer (`potc`); found from the files when omitted.
    #[arg(long, global = true)]
    game: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// What a game folder, an archive or a scene holds. With a game folder, an archive path shows that file.
    Info {
        target: PathBuf,
        path: Option<String>,
    },
    /// Decompresses the files whose archive path matches a regular expression into a folder.
    Extract {
        game_dir: PathBuf,
        pattern: String,
        out: PathBuf,
    },
    /// Round trip: every archive index, then every scene matching the pattern (all `.gsc` by default) read and written
    /// again must give the same bytes.
    Check {
        game_dir: PathBuf,
        #[arg(default_value = r"\.gsc$")]
        pattern: String,
        /// Also decompress every file of every archive.
        #[arg(long)]
        decompress: bool,
    },
    /// Writes a PATCH.DAT from `archive/path=file` pairs, on top of an existing patch with --base.
    Patch {
        out: PathBuf,
        files: Vec<String>,
        #[arg(long)]
        base: Option<PathBuf>,
    },
    /// Changes a scene.
    Scene {
        #[command(subcommand)]
        command: SceneCommand,
    },
    /// Installs the latest release over this executable (the only command that goes on the network).
    Update {
        /// Only say whether a newer version exists.
        #[arg(long)]
        check: bool,
        /// Install this release tag (e.g. v0.2.0), newer or not.
        #[arg(long)]
        tag: Option<String>,
    },
}

#[derive(Subcommand)]
enum SceneCommand {
    /// Reads a scene and writes it again, unchanged.
    Rewrite { input: PathBuf, output: PathBuf },
    /// Sets the diffuse colour (ARGB, hexadecimal) of a material, by index or by name.
    SetColour {
        input: PathBuf,
        material: String,
        argb: String,
        output: PathBuf,
    },
    /// Sets the colour map (texture slot 0, and its copy) of a material, or of `all` that have one, to a texture of
    /// TXGH, by index or as the colour map of the material named.
    SetTexture {
        input: PathBuf,
        material: String,
        texture: String,
        output: PathBuf,
    },
}

fn layer(cli: &Option<String>) -> Result<Option<&'static dyn Layer>> {
    match cli {
        None => Ok(None),
        Some(id) => layers::by_id(id)
            .map(Some)
            .with_context(|| format!("no layer named {id}")),
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let layer = layer(&cli.game)?;
    match cli.command {
        Command::Info { target, path } => info(&target, path.as_deref(), layer),
        Command::Extract {
            game_dir,
            pattern,
            out,
        } => extract(&game_dir, &pattern, &out, layer),
        Command::Check {
            game_dir,
            pattern,
            decompress,
        } => check(&game_dir, &pattern, decompress, layer),
        Command::Patch { out, files, base } => write_patch(&out, &files, base.as_deref(), layer),
        Command::Scene { command } => scene(command, layer),
        Command::Update { check, tag } => update::run(check, tag.as_deref()),
    }
}

fn info(target: &Path, path: Option<&str>, layer: Option<&'static dyn Layer>) -> Result<()> {
    if target.is_dir() {
        let game = Game::open(target, layer)?;
        if let Some(p) = path {
            let data = game.read(p)?;
            return info_bytes(p, &data, Some(game.layer));
        }
        println!("{} ({})", game.layer.name(), game.layer.id());
        for a in &game.archives {
            let n = a.index.entries.len();
            let packed = a.index.entries.iter().filter(|e| e.compressed()).count();
            println!(
                "  {}: {n} files, {packed} compressed, index version {}",
                a.path.display(),
                a.index.version
            );
        }
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for p in game.files.keys() {
            let ext = p
                .rsplit_once('.')
                .map(|(_, e)| e.to_string())
                .unwrap_or_default();
            *kinds.entry(ext).or_default() += 1;
        }
        println!("  {} paths", game.files.len());
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (k, n) in kinds.iter().take(15) {
            println!("    .{k}: {n}");
        }
        return Ok(());
    }
    let data = std::fs::read(target)?;
    let name = target.display().to_string();
    if name.to_uppercase().ends_with(".DAT") {
        let a = Archive::open(target)?;
        println!(
            "{name}: {} files, index version {}",
            a.index.entries.len(),
            a.index.version
        );
        for (p, e) in a
            .index
            .files()?
            .iter()
            .take(path.map_or(20, |_| usize::MAX))
        {
            let entry = a.index.entries[*e];
            println!("  {:>10} {:>10} {p}", entry.size, entry.packed);
        }
        return Ok(());
    }
    info_bytes(&name, &data, layer)
}

fn info_bytes(name: &str, data: &[u8], layer: Option<&'static dyn Layer>) -> Result<()> {
    let scene = Scene::parse(data, layer)?;
    println!(
        "{name}: {} bytes, {} ({})",
        data.len(),
        scene.layer.name(),
        scene.layer.id()
    );
    for (s, i) in scene.segments.iter().zip(&scene.info) {
        let objects = i.objects.map_or("?".into(), |o| o.to_string());
        print!(
            "  {:#08x}..{:#08x} {:<24} objects {objects}",
            i.start,
            i.end,
            s.label()
        );
        match s {
            Segment::Textures(Some(t)) => {
                print!(", version {}, {} textures", t.version, t.entries.len())
            }
            Segment::Bounds(b) => print!(", version {:#x}, {} boxes", b.version, b.boxes.len() / 2),
            Segment::Mesh(Some(m)) => print!(
                ", version {:#x}, {} draws, {} vertex and {} index buffers, first id {}{}",
                m.version,
                m.draws.len(),
                m.vertex_buffers.len(),
                m.index_buffers.len(),
                m.first_id,
                if scene.mesh_counted {
                    " (counted)"
                } else {
                    " (from its references)"
                }
            ),
            Segment::Materials(Some(m)) => print!(
                ", version {:#x}, {} materials, {} shaders",
                m.version,
                m.materials.len(),
                m.shaders.as_ref().map_or(0, |c| c.shaders.len())
            ),
            Segment::Display(d) => print!(
                ", version {}, {} commands, {} placements, {} specials",
                d.version,
                d.commands.len(),
                d.matrices.len(),
                d.specials.len()
            ),
            Segment::Opaque { reason, .. } => print!(" ({reason})"),
            _ => {}
        }
        println!();
    }
    println!("  {} DDS images", scene.images.dds.len());
    if let Some(m) = scene.materials() {
        for (i, x) in m.materials.iter().enumerate() {
            println!(
                "    material {i}: {} colour {:08x}",
                x.name(),
                x.u32("colour").unwrap_or(0)
            );
        }
    }
    let same = scene.to_bytes() == data;
    println!(
        "  round trip: {}",
        if same { "same bytes" } else { "DIFFERENT" }
    );
    Ok(())
}

fn extract(dir: &Path, pattern: &str, out: &Path, layer: Option<&'static dyn Layer>) -> Result<()> {
    let game = Game::open(dir, layer)?;
    let re = Regex::new(pattern)?;
    let paths: Vec<_> = game.files.iter().filter(|(p, _)| re.is_match(p)).collect();
    paths
        .par_iter()
        .try_for_each(|&(p, &(a, e))| -> Result<()> {
            let data = game.archives[a].read(e).with_context(|| p.to_string())?;
            let dest = out.join(p.as_str());
            std::fs::create_dir_all(dest.parent().unwrap())?;
            std::fs::write(&dest, data)?;
            Ok(())
        })?;
    println!("{} files extracted to {}", paths.len(), out.display());
    Ok(())
}

fn check(
    dir: &Path,
    pattern: &str,
    decompress: bool,
    layer: Option<&'static dyn Layer>,
) -> Result<()> {
    let game = Game::open(dir, layer)?;
    let mut failed = 0;
    for a in &game.archives {
        let same = a.index.to_bytes() == a.index_bytes;
        failed += !same as usize;
        println!(
            "{}: index {}",
            a.path.display(),
            if same { "same bytes" } else { "DIFFERENT" }
        );
        if decompress {
            let bad = AtomicUsize::new(0);
            (0..a.index.entries.len()).into_par_iter().for_each(|e| {
                if let Err(err) = a.read(e) {
                    bad.fetch_add(1, Ordering::Relaxed);
                    eprintln!("  entry {e}: {err}");
                }
            });
            let bad = bad.into_inner();
            failed += bad;
            println!(
                "  {} entries decompressed, {bad} failed",
                a.index.entries.len()
            );
        }
    }
    let re = Regex::new(pattern)?;
    let paths: Vec<_> = game.files.iter().filter(|(p, _)| re.is_match(p)).collect();
    struct Outcome {
        path: String,
        error: Option<String>,
        parts: Vec<String>,
        opaque: Vec<String>,
        counted: bool,
        size: usize,
    }
    let outcomes: Vec<Outcome> = paths
        .par_iter()
        .map(|&(p, &(a, e))| {
            let mut o = Outcome {
                path: p.to_string(),
                error: None,
                parts: vec![],
                opaque: vec![],
                counted: false,
                size: 0,
            };
            let data = match game.archives[a].read(e) {
                Ok(d) => d,
                Err(err) => {
                    o.error = Some(format!("read: {err}"));
                    return o;
                }
            };
            o.size = data.len();
            match Scene::parse(&data, Some(game.layer)) {
                Err(err) => o.error = Some(format!("parse: {err}")),
                Ok(s) => {
                    o.counted = s.mesh_counted;
                    for seg in &s.segments {
                        match seg {
                            Segment::Opaque { parts, reason, .. } => {
                                for p in parts {
                                    o.opaque.push(format!("{p:?}: {}", shorten(reason)));
                                }
                            }
                            other => o.parts.push(other.label()),
                        }
                    }
                    let out = s.to_bytes();
                    if out != data {
                        let at = out
                            .iter()
                            .zip(&data)
                            .position(|(x, y)| x != y)
                            .unwrap_or(out.len().min(data.len()));
                        o.error = Some(format!(
                            "written {} bytes for {}, first difference at {at:#x}",
                            out.len(),
                            data.len()
                        ));
                    }
                }
            }
            o
        })
        .collect();
    let mut typed: BTreeMap<String, usize> = BTreeMap::new();
    // per reason: how many scenes, and the smallest one (to study it)
    let mut opaque: HashMap<String, (usize, usize, String)> = HashMap::new();
    let mut counted = 0;
    for o in &outcomes {
        for p in &o.parts {
            *typed.entry(p.clone()).or_default() += 1;
        }
        for p in &o.opaque {
            let e = opaque
                .entry(p.clone())
                .or_insert((0, usize::MAX, String::new()));
            e.0 += 1;
            if o.size < e.1 {
                (e.1, e.2) = (o.size, o.path.clone());
            }
        }
        counted += o.counted as usize;
        if let Some(e) = &o.error {
            failed += 1;
            println!("FAIL {}: {e}", o.path);
        }
    }
    println!(
        "\n{} scenes, {} with the same bytes",
        outcomes.len(),
        outcomes.iter().filter(|o| o.error.is_none()).count()
    );
    println!("MESH numbered from the count of the objects before it: {counted}");
    println!("Typed:");
    for (k, n) in &typed {
        println!("  {n:>5} {k}");
    }
    println!("Opaque:");
    let mut opaque: Vec<_> = opaque.into_iter().collect();
    opaque.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
    for (k, (n, size, path)) in opaque {
        println!("  {n:>5} {k}  [smallest: {path}, {size} bytes]");
    }
    if failed > 0 {
        bail!("{failed} failures");
    }
    Ok(())
}

/// A reason without the offsets, so that the same reason counts once.
fn shorten(reason: &str) -> String {
    let r = reason.split_once(": ").map_or(
        reason,
        |(a, b)| if a.starts_with("at ") { b } else { reason },
    );
    r.split(" at 0x").next().unwrap_or(r).to_string()
}

fn write_patch(
    out: &Path,
    pairs: &[String],
    base: Option<&Path>,
    layer: Option<&'static dyn Layer>,
) -> Result<()> {
    let layer = layer.unwrap_or(layers::all()[0]);
    let mut files = match base {
        Some(b) => patch::read(&std::fs::read(b)?)?,
        None => BTreeMap::new(),
    };
    for p in pairs {
        let (path, file) = p
            .split_once('=')
            .with_context(|| format!("{p}: expected archive/path=file"))?;
        files.insert(
            path.to_string(),
            std::fs::read(file).with_context(|| file.to_string())?,
        );
    }
    std::fs::write(out, patch::build(layer, &files)?)?;
    println!("{} {} files", out.display(), files.len());
    Ok(())
}

fn scene(command: SceneCommand, layer: Option<&'static dyn Layer>) -> Result<()> {
    match command {
        SceneCommand::Rewrite { input, output } => {
            let data = std::fs::read(&input)?;
            let s = Scene::parse(&data, layer)?;
            let out = s.to_bytes();
            std::fs::write(&output, &out)?;
            println!(
                "{}: {} bytes, {}",
                output.display(),
                out.len(),
                if out == data { "same bytes" } else { "changed" }
            );
        }
        SceneCommand::SetColour {
            input,
            material,
            argb,
            output,
        } => {
            let data = std::fs::read(&input)?;
            let mut s = Scene::parse(&data, layer)?;
            let colour = u32::from_str_radix(argb.trim_start_matches("0x"), 16)?;
            let m = s.materials_mut().context("no typed UMTL in this scene")?;
            let i = match material.parse::<usize>() {
                Ok(i) => i,
                Err(_) => m
                    .materials
                    .iter()
                    .position(|x| x.name() == material)
                    .with_context(|| format!("no material named {material}"))?,
            };
            let mat = m
                .materials
                .get_mut(i)
                .with_context(|| format!("no material {i}"))?;
            let name = mat.name();
            if let Some(Value::U32(v)) = mat.get_mut("colour") {
                v[0] = colour;
            }
            std::fs::write(&output, s.to_bytes())?;
            println!(
                "{}: material {i} ({name}) set to {colour:08x}",
                output.display()
            );
        }
        SceneCommand::SetTexture {
            input,
            material,
            texture,
            output,
        } => {
            let data = std::fs::read(&input)?;
            let mut s = Scene::parse(&data, layer)?;
            let count = s.textures().map_or(0, |t| t.entries.len());
            let m = s.materials_mut().context("no typed UMTL in this scene")?;
            let find = |name: &str| m.materials.iter().position(|x| x.name() == name);
            let t = match texture.parse::<u32>() {
                Ok(t) => t,
                Err(_) => {
                    let i =
                        find(&texture).with_context(|| format!("no material named {texture}"))?;
                    m.materials[i]
                        .u32("colour_texture")
                        .context("no colour_texture")?
                }
            };
            if t as usize >= count {
                bail!("texture {t} of {count}");
            }
            let targets: Vec<usize> = match material.as_str() {
                "all" => (0..m.materials.len()).collect(),
                name => vec![
                    name.parse()
                        .ok()
                        .or_else(|| find(name))
                        .with_context(|| format!("no material {name}"))?,
                ],
            };
            let mut changed = 0;
            for i in targets {
                let mat = &mut m.materials[i];
                // only materials with a colour map: shadow casters and plain colours stay as they are
                let Some(Value::U32(slots)) = mat.get_mut("textures") else {
                    continue;
                };
                if slots[0] == u32::MAX {
                    continue;
                }
                slots[0] = t;
                if let Some(Value::U32(c)) = mat.get_mut("colour_texture") {
                    c[0] = t;
                }
                changed += 1;
            }
            std::fs::write(&output, s.to_bytes())?;
            println!(
                "{}: {changed} materials now use texture {t}",
                output.display()
            );
        }
    }
    Ok(())
}
