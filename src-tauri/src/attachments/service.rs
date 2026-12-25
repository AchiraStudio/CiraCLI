//! Files that travel with a chat, in both directions. Everything shown in the app
//! is copied under one folder, which is also the only folder the app will read back.
use crate::app::errors::{AppError, AppResult};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const MAX_BYTES: u64 = 50 * 1024 * 1024;
const MAX_OUTPUTS: usize = 20;
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", "dist", "build", ".next", ".venv"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Attachment {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn kind_of(name: &str) -> &'static str {
    match extension(name).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => "image",
        "pdf" => "pdf",
        "mp4" | "webm" | "mov" | "mkv" => "video",
        "mp3" | "wav" | "ogg" | "m4a" | "flac" => "audio",
        "txt" | "md" | "json" | "csv" | "log" | "xml" | "yaml" | "yml" | "toml" | "rs" | "ts" | "tsx" | "js" | "py"
        | "html" | "css" => "text",
        _ => "file",
    }
}

pub fn is_media(kind: &str) -> bool {
    matches!(kind, "image" | "pdf" | "video" | "audio")
}

pub fn mime_of(name: &str) -> &'static str {
    match extension(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

fn extension_for_mime(mime: &str) -> Option<&'static str> {
    Some(match mime.split(';').next()?.trim() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "application/json" => "json",
        _ => return None,
    })
}

/// A file name that is safe to create on Windows and cannot leave its folder.
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']);
    if cleaned.is_empty() {
        return "file".into();
    }
    if cleaned.chars().count() <= 100 {
        return cleaned.to_string();
    }
    let ext = extension(cleaned);
    let stem: String = cleaned.chars().take(90).collect();
    if ext.is_empty() { stem } else { format!("{stem}.{ext}") }
}

fn describe(path: &Path, size: u64) -> Attachment {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Attachment { path: path.to_string_lossy().to_string(), kind: kind_of(&name).into(), name, size }
}

pub fn new_dir(root: &Path) -> AppResult<PathBuf> {
    let dir = root.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn too_big() -> AppError {
    AppError::Invalid(format!("Files are limited to {} MB.", MAX_BYTES / 1024 / 1024))
}

pub fn store_bytes(root: &Path, name: &str, bytes: &[u8]) -> AppResult<Attachment> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(too_big());
    }
    let path = new_dir(root)?.join(safe_name(name));
    std::fs::write(&path, bytes)?;
    Ok(describe(&path, bytes.len() as u64))
}

pub fn store_file(root: &Path, source: &Path) -> AppResult<Attachment> {
    let meta = std::fs::metadata(source)?;
    if !meta.is_file() {
        return Err(AppError::Invalid("Only files can be attached, not folders.".into()));
    }
    if meta.len() > MAX_BYTES {
        return Err(too_big());
    }
    let name = source.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let path = new_dir(root)?.join(safe_name(&name));
    std::fs::copy(source, &path)?;
    Ok(describe(&path, meta.len()))
}

/// Resolves a path and refuses anything outside the attachments folder.
pub fn inside(root: &Path, path: &str) -> AppResult<PathBuf> {
    let root = std::fs::canonicalize(root)?;
    let full = std::fs::canonicalize(path)?;
    if full.starts_with(&root) && full != root {
        Ok(full)
    } else {
        Err(AppError::Invalid("That file is not an attachment.".into()))
    }
}

pub fn data_url(path: &Path) -> AppResult<String> {
    if std::fs::metadata(path)?.len() > MAX_BYTES {
        return Err(too_big());
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(std::fs::read(path)?);
    Ok(format!("data:{};base64,{encoded}", mime_of(&path.to_string_lossy())))
}

pub fn download(root: &Path, url: &str) -> AppResult<Attachment> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(AppError::Invalid("Enter a link that starts with http:// or https://".into()));
    }
    let failed = |e: ureq::Error| AppError::Invalid(format!("Could not download that link: {e}"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(failed)?;
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    if mime.starts_with("text/html") {
        return Err(AppError::Invalid("That link is a web page. Use a direct link to the file.".into()));
    }
    let bytes = response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(failed)?;
    let mut name = safe_name(url.split(['?', '#']).next().unwrap_or_default());
    if extension(&name).is_empty()
        && let Some(ext) = extension_for_mime(&mime)
    {
        name = format!("{name}.{ext}");
    }
    store_bytes(root, &name, &bytes)
}

pub fn copy_to_clipboard(path: &Path) -> AppResult<()> {
    let failed = |e: arboard::Error| AppError::Internal(format!("Clipboard unavailable: {e}"));
    arboard::Clipboard::new().map_err(failed)?.set().file_list(&[path]).map_err(failed)
}

/// Opens the Windows snipping overlay and waits for the snip to reach the clipboard.
/// Returns `None` if nothing new arrives in time.
pub fn capture_region(root: &Path) -> AppResult<Option<Attachment>> {
    if !cfg!(windows) {
        return Err(AppError::Invalid("Screen capture is Windows only. Paste a screenshot instead.".into()));
    }
    let failed = |e: arboard::Error| AppError::Internal(format!("Clipboard unavailable: {e}"));
    let mut clipboard = arboard::Clipboard::new().map_err(failed)?;
    let before = clipboard.get_image().ok().map(|i| i.bytes.into_owned());
    std::process::Command::new("explorer").arg("ms-screenclip:").spawn()?;

    for _ in 0..120 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let Ok(image) = clipboard.get_image() else { continue };
        if before.as_deref() == Some(image.bytes.as_ref()) {
            continue;
        }
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, image.width as u32, image.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let encode_failed = |e: png::EncodingError| AppError::Internal(e.to_string());
        let mut writer = encoder.write_header().map_err(encode_failed)?;
        writer.write_image_data(&image.bytes).map_err(encode_failed)?;
        writer.finish().map_err(encode_failed)?;
        return store_bytes(root, "screenshot.png", &out).map(Some);
    }
    Ok(None)
}

/// Images, PDFs, audio and video under `dir` that changed after `since`.
pub fn changed_media(dir: &Path, since: SystemTime) -> Vec<PathBuf> {
    ignore::WalkBuilder::new(dir)
        .standard_filters(false)
        .max_depth(Some(6))
        .filter_entry(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        .build()
        .take(20_000)
        .filter_map(Result::ok)
        .filter(|e| is_media(kind_of(&e.file_name().to_string_lossy())))
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|t| t >= since)))
        .map(|e| e.into_path())
        .take(MAX_OUTPUTS)
        .collect()
}

/// Targets of `![alt](path)` in a reply that are not web links.
pub fn markdown_images(text: &str) -> Vec<String> {
    text.split("![")
        .skip(1)
        .filter_map(|part| {
            let target = &part[part.find("](")? + 2..];
            let target = &target[..target.find(')')?];
            let target = target.trim().trim_matches(['<', '>']).trim_start_matches("file:///");
            (!target.is_empty() && !target.contains("://") && !target.starts_with("data:")).then(|| target.to_string())
        })
        .collect()
}

/// Gathers what a run produced into `outbox` and describes it for the chat.
/// `found` are files discovered elsewhere; only media among them is taken.
pub fn collect_outputs(outbox: &Path, found: Vec<PathBuf>) -> Vec<Attachment> {
    let mut seen = HashSet::new();
    let mut taken = Vec::new();

    let own = std::fs::read_dir(outbox).into_iter().flatten().filter_map(Result::ok).map(|e| e.path());
    for path in own.filter(|p| p.is_file()).take(MAX_OUTPUTS) {
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if meta.len() > MAX_BYTES {
            continue;
        }
        seen.insert(std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone()));
        taken.push(describe(&path, meta.len()));
    }

    for source in found {
        if taken.len() >= MAX_OUTPUTS {
            break;
        }
        let Ok(full) = std::fs::canonicalize(&source) else { continue };
        let Some(name) = source.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        if !is_media(kind_of(&name)) || !seen.insert(full) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&source) else { continue };
        if !meta.is_file() || meta.len() > MAX_BYTES {
            continue;
        }
        let mut dest = outbox.join(safe_name(&name));
        let mut n = 1;
        while dest.exists() {
            n += 1;
            dest = outbox.join(format!("{n}-{}", safe_name(&name)));
        }
        if std::fs::copy(&source, &dest).is_ok() {
            taken.push(describe(&dest, meta.len()));
        }
    }
    taken
}

/// Removes the folders that held a deleted chat's files.
pub fn remove(root: &Path, attachments: &[Attachment]) {
    for a in attachments {
        if let Ok(full) = inside(root, &a.path)
            && let Some(dir) = full.parent()
            && Some(dir) != std::fs::canonicalize(root).ok().as_deref()
        {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ciracli-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn names_cannot_leave_their_folder() {
        assert_eq!(safe_name("../../evil.png"), "evil.png");
        assert_eq!(safe_name("C:\\x\\a?b.txt"), "a_b.txt");
        assert_eq!(safe_name(".."), "file");
    }

    #[test]
    fn only_attachment_paths_can_be_read_back() {
        let root = temp();
        let outside = temp().join("secret.txt");
        std::fs::write(&outside, "x").unwrap();
        let stored = store_bytes(&root, "ok.png", b"x").unwrap();
        assert!(inside(&root, &stored.path).is_ok());
        assert!(inside(&root, &outside.to_string_lossy()).is_err());
    }

    #[test]
    fn outputs_include_new_media_and_referenced_images() {
        let (root, work) = (temp(), temp());
        let since = SystemTime::now() - std::time::Duration::from_secs(5);
        std::fs::write(work.join("render.png"), b"x").unwrap();
        std::fs::write(work.join("notes.txt"), b"x").unwrap();
        assert_eq!(changed_media(&work, since).len(), 1);
        assert_eq!(markdown_images("a ![s](out/a.png) ![w](https://x/y.png)"), vec!["out/a.png"]);

        let outbox = new_dir(&root).unwrap();
        let got = collect_outputs(&outbox, vec![work.join("render.png"), work.join("render.png"), work.join("notes.txt")]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, "image");
    }
}
