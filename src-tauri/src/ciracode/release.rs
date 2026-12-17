//! Getting a CiraCode release onto this computer. Nothing is installed unless a
//! manifest signed with CiraCLI's own key names it and its hash matches.

use crate::app::errors::{AppError, AppResult};
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where CI publishes the newest release. The override is for testing: whatever
/// it points at must still carry a valid signature.
const CHANNEL: &str = "https://github.com/AchiraStudio/CiraCLI/releases/download/ciracode-channel";
const MANIFEST: &str = "ciracode-win32-x64.json";
const MAX_ZIP: u64 = 1_500 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Upstream {
    pub tag: String,
    pub commit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub upstream: Upstream,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

fn fail(what: impl Into<String>) -> AppError {
    AppError::Invalid(what.into())
}

/// `1.151.0-cira.2` as numbers, so versions order correctly.
pub fn version_key(version: &str) -> Option<[u64; 4]> {
    let (upstream, revision) = version.split_once("-cira.")?;
    let mut parts = upstream.split('.').map(str::parse::<u64>);
    let key = [parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?, revision.parse().ok()?];
    parts.next().is_none().then_some(key)
}

/// Only ever forwards: an older or odd version is never "an update".
pub fn is_newer(candidate: &str, installed: &str) -> bool {
    match (version_key(candidate), version_key(installed)) {
        (Some(new), Some(old)) => new > old,
        _ => false,
    }
}

/// The updater's public key, so both kinds of update are signed alike.
fn public_key() -> AppResult<PublicKey> {
    let config: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json"))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let encoded = config["plugins"]["updater"]["pubkey"].as_str().unwrap_or_default();
    let text = STANDARD.decode(encoded).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    PublicKey::decode(&text).map_err(|e| AppError::Internal(format!("bad update key: {e}")))
}

/// `signature` is the `.sig` file `tauri signer sign` writes.
fn verify(manifest: &[u8], signature: &str, key: &PublicKey) -> AppResult<()> {
    let refused = || fail("The CiraCode release list is not signed by CiraCLI, so nothing was installed.");
    let text = STANDARD.decode(signature.trim()).ok().and_then(|b| String::from_utf8(b).ok()).ok_or_else(refused)?;
    let signature = Signature::decode(&text).map_err(|_| refused())?;
    key.verify(manifest, &signature, true).map_err(|_| refused())
}

fn channel() -> (String, bool) {
    match std::env::var("CIRACLI_CIRACODE_CHANNEL") {
        Ok(url) if !url.is_empty() => (url.trim_end_matches('/').to_string(), true),
        _ => (CHANNEL.into(), false),
    }
}

fn get(url: &str, timeout: Duration) -> AppResult<ureq::http::Response<ureq::Body>> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into();
    agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => fail("No CiraCode release has been published yet."),
        e => fail(format!("Could not reach the CiraCode release: {e}")),
    })
}

fn small_file(url: &str) -> AppResult<Vec<u8>> {
    let mut bytes = Vec::new();
    get(url, Duration::from_secs(60))?.into_body().into_reader().take(64 * 1024).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The newest published release, verified.
pub fn latest() -> AppResult<Manifest> {
    let (base, testing) = channel();
    let body = small_file(&format!("{base}/{MANIFEST}"))?;
    let signature = small_file(&format!("{base}/{MANIFEST}.sig"))?;
    verify(&body, &String::from_utf8_lossy(&signature), &public_key()?)?;
    let mut manifest: Manifest =
        serde_json::from_slice(&body).map_err(|e| fail(format!("The CiraCode release list is unreadable: {e}")))?;
    if version_key(&manifest.version).is_none() {
        return Err(fail(format!("`{}` is not a CiraCode version.", manifest.version)));
    }
    if testing {
        // The zip sits beside the manifest.
        let name = manifest.url.rsplit('/').next().unwrap_or_default();
        manifest.url = format!("{base}/{name}");
    } else if !manifest.url.starts_with("https://github.com/") {
        return Err(fail("The CiraCode release points somewhere unexpected."));
    }
    Ok(manifest)
}

/// Downloads the release zip, reporting percent done, and checks its size and hash.
pub fn download(manifest: &Manifest, dir: &Path, mut progress: impl FnMut(u8)) -> AppResult<PathBuf> {
    if manifest.size == 0 || manifest.size > MAX_ZIP {
        return Err(fail("The CiraCode release has an impossible size."));
    }
    std::fs::create_dir_all(dir)?;
    let target = dir.join(format!("{}.zip", manifest.version));
    let part = dir.join(format!("{}.zip.part", manifest.version));
    let mut reader = get(&manifest.url, Duration::from_secs(60 * 60))?.into_body().into_reader();
    let mut file = File::create(&part)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let (mut done, mut shown) = (0u64, 0u8);
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        done += read as u64;
        if done > manifest.size {
            break;
        }
        hash.update(&buffer[..read]);
        file.write_all(&buffer[..read])?;
        let percent = (done * 100 / manifest.size) as u8;
        if percent != shown {
            shown = percent;
            progress(percent);
        }
    }
    drop(file);
    let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done != manifest.size || !actual.eq_ignore_ascii_case(&manifest.sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(fail("The CiraCode download was damaged, so it was not installed. Try again."));
    }
    std::fs::rename(&part, &target)?;
    Ok(target)
}

/// Unpacks into a new folder. Entries that would land outside it are refused.
pub fn extract(zip_path: &Path, into: &Path) -> AppResult<()> {
    let broken = |e: zip::result::ZipError| fail(format!("The CiraCode download could not be unpacked: {e}"));
    let mut archive = zip::ZipArchive::new(File::open(zip_path)?).map_err(broken)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(broken)?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(fail("The CiraCode download contains an unsafe path."));
        };
        let target = into.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::io::copy(&mut entry, &mut File::create(&target)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_only_move_forward() {
        assert!(is_newer("1.151.0-cira.2", "1.151.0-cira.1"));
        assert!(is_newer("1.152.0-cira.1", "1.151.9-cira.9"));
        assert!(is_newer("1.151.10-cira.1", "1.151.9-cira.1"));
        assert!(!is_newer("1.151.0-cira.1", "1.151.0-cira.1"));
        assert!(!is_newer("1.150.0-cira.9", "1.151.0-cira.1"));
        assert!(!is_newer("9.9.9", "1.151.0-cira.1"));
        assert_eq!(version_key("../../1.0.0-cira.1"), None);
    }

    #[test]
    fn refuses_what_the_key_did_not_sign() {
        let key = public_key().unwrap();
        assert!(verify(b"{}", "bm90IGEgc2lnbmF0dXJl", &key).is_err());
        assert!(verify(b"{}", "", &key).is_err());
    }

    #[test]
    fn unpacks_inside_its_folder_only() {
        let root = std::env::temp_dir().join(format!("ciracli-zip-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let pack = |name: &str, entry: &str| {
            let path = root.join(name);
            let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
            zip.start_file(entry, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"ok").unwrap();
            zip.finish().unwrap();
            path
        };
        extract(&pack("good.zip", "bin/a.txt"), &root.join("good")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("good/bin/a.txt")).unwrap(), "ok");
        assert!(extract(&pack("bad.zip", "../escaped.txt"), &root.join("bad")).is_err());
        assert!(!root.join("escaped.txt").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
