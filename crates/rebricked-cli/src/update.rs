//! `rebricked update`: install the latest GitHub Release of the CLI over the running binary.
//!
//! On demand only: nothing else in the CLI goes on the network. The release's asset for this target
//! (`rebricked-<version>-<target>.<zip|tar.gz>`, see `.github/workflows/release.yml`) is downloaded with its `.sha256`,
//! checked, unpacked, and only then replaces the executable: a failed download, a wrong checksum or no network leaves
//! it untouched. No token is built in; `GH_TOKEN` or `GITHUB_TOKEN`, if set, is sent to GitHub (a private repository
//! needs one).

use std::io::Read;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const REPO: &str = "Laconiq/rebricked-studio";
pub const TARGET: &str = env!("TARGET");
const BINARY: &str = "rebricked";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    /// The API URL of the asset (downloaded with `Accept: application/octet-stream`).
    url: String,
}

/// The archive a release holds for `target`.
pub fn asset_name(version: &str, target: &str) -> String {
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("{BINARY}-{version}-{target}.{ext}")
}

fn get(url: &str, accept: &str) -> Result<Vec<u8>> {
    let mut req = ureq::get(url)
        .header("User-Agent", BINARY)
        .header("Accept", accept);
    if let Ok(token) = std::env::var("GH_TOKEN").or_else(|_| std::env::var("GITHUB_TOKEN")) {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    let mut resp = req.call().with_context(|| format!("GET {url}"))?;
    Ok(resp
        .body_mut()
        .with_config()
        .limit(200 << 20)
        .read_to_vec()?)
}

fn release(tag: Option<&str>) -> Result<Release> {
    let url = match tag {
        Some(t) => format!("https://api.github.com/repos/{REPO}/releases/tags/{t}"),
        None => format!("https://api.github.com/repos/{REPO}/releases/latest"),
    };
    let body = get(&url, "application/vnd.github+json").context(match tag {
        Some(t) => format!("no release {t} (or offline)"),
        None => "no stable release yet (or offline)".to_string(),
    })?;
    Ok(serde_json::from_slice(&body)?)
}

/// Checks `data` against a `sha256sum` line for `name`.
pub fn verify(data: &[u8], sums: &[u8], name: &str) -> Result<()> {
    let sums = String::from_utf8_lossy(sums);
    let expected = sums
        .lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let (sum, file) = (it.next()?, it.next()?);
            (file.trim_start_matches('*') == name).then(|| sum.to_lowercase())
        })
        .with_context(|| format!("no checksum for {name}"))?;
    let got: String = Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got != expected {
        bail!("checksum mismatch for {name}: {got}, expected {expected}");
    }
    Ok(())
}

/// The binary inside a release archive.
pub fn unpack(archive: &[u8], name: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive))?;
        zip.by_name(&format!("{BINARY}.exe"))?
            .read_to_end(&mut out)?;
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
        let mut found = false;
        for e in tar.entries()? {
            let mut e = e?;
            if e.path()?.file_name().is_some_and(|f| f == BINARY) {
                e.read_to_end(&mut out)?;
                found = true;
                break;
            }
        }
        if !found {
            bail!("no {BINARY} in {name}");
        }
    }
    Ok(out)
}

/// Writes `binary` next to the running executable, then swaps it in.
fn install(binary: &[u8]) -> Result<()> {
    let exe = std::env::current_exe()?;
    let tmp = exe.with_extension("update");
    std::fs::write(&tmp, binary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    let done = self_replace::self_replace(&tmp);
    let _ = std::fs::remove_file(&tmp);
    done.context("replacing the executable")
}

/// `check`: only say whether a newer version exists. `tag`: install that release, newer or not.
pub fn run(check: bool, tag: Option<&str>) -> Result<()> {
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION"))?;
    let rel = release(tag)?;
    let version = rel.tag_name.trim_start_matches('v');
    let newer = semver::Version::parse(version)? > current;
    if tag.is_none() && !newer {
        println!(
            "{BINARY} {current} is up to date (latest: {})",
            rel.tag_name
        );
        return Ok(());
    }
    if check {
        println!("{BINARY} {version} is available (this is {current}): run `{BINARY} update`");
        return Ok(());
    }
    let name = asset_name(version, TARGET);
    let asset = |n: &str| {
        rel.assets
            .iter()
            .find(|a| a.name == n)
            .with_context(|| format!("release {} has no {n}", rel.tag_name))
    };
    let archive = get(&asset(&name)?.url, "application/octet-stream")?;
    let sums = get(
        &asset(&format!("{name}.sha256"))?.url,
        "application/octet-stream",
    )?;
    verify(&archive, &sums, &name)?;
    install(&unpack(&archive, &name)?)?;
    println!("{BINARY} {current} -> {version}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn asset_names_follow_the_release_workflow() {
        assert_eq!(
            asset_name("1.2.3", "x86_64-pc-windows-msvc"),
            "rebricked-1.2.3-x86_64-pc-windows-msvc.zip"
        );
        assert_eq!(
            asset_name("1.2.3", "aarch64-apple-darwin"),
            "rebricked-1.2.3-aarch64-apple-darwin.tar.gz"
        );
    }

    #[test]
    fn a_wrong_checksum_is_refused() {
        let data = b"binary";
        let sum: String = Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let line = format!("{sum}  a.zip\n");
        assert!(verify(data, line.as_bytes(), "a.zip").is_ok());
        assert!(verify(b"other", line.as_bytes(), "a.zip").is_err());
        assert!(verify(data, line.as_bytes(), "b.zip").is_err());
    }

    #[test]
    fn both_archive_kinds_unpack() {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("rebricked.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"exe").unwrap();
        let zip = zip.finish().unwrap().into_inner();
        assert_eq!(unpack(&zip, "x.zip").unwrap(), b"exe");

        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        let mut h = tar::Header::new_gnu();
        h.set_size(3);
        h.set_mode(0o755);
        h.set_cksum();
        tar.append_data(&mut h, "rebricked", &b"elf"[..]).unwrap();
        let tgz = tar.into_inner().unwrap().finish().unwrap();
        assert_eq!(unpack(&tgz, "x.tar.gz").unwrap(), b"elf");
        assert!(unpack(&tgz, "x.zip").is_err());
    }
}
