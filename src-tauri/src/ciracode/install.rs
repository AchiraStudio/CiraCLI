//! Versions live side by side, so an update never touches files in use: applying
//! one is writing down which folder is current, and rolling back is the reverse.

use crate::app::errors::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The extension that puts CiraCLI's assistant in CiraCode.
const EXTENSION: &[(&str, &str)] = &[
    ("package.json", include_str!("../../../ciracode/extension/package.json")),
    ("extension.js", include_str!("../../../ciracode/extension/extension.js")),
    ("icon.svg", include_str!("../../../ciracode/extension/icon.svg")),
    ("themes/light.json", include_str!("../../../ciracode/extension/themes/light.json")),
    ("themes/dark.json", include_str!("../../../ciracode/extension/themes/dark.json")),
];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Installed {
    pub current: Option<String>,
    pub previous: Option<String>,
    /// Downloaded and checked, waiting for CiraCode to be closed.
    pub staged: Option<String>,
}

pub fn read(root: &Path) -> Installed {
    std::fs::read_to_string(root.join("current.json"))
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

pub fn write(root: &Path, installed: &Installed) -> AppResult<()> {
    std::fs::create_dir_all(root)?;
    let json = serde_json::to_string_pretty(installed).map_err(|e| AppError::Internal(e.to_string()))?;
    // Replaced in one step, so a crash leaves the old record rather than half of one.
    let next = root.join("current.json.new");
    std::fs::write(&next, json)?;
    std::fs::rename(next, root.join("current.json"))?;
    Ok(())
}

pub fn version_dir(root: &Path, version: &str) -> PathBuf {
    root.join("versions").join(version)
}

pub fn executable(dir: &Path) -> PathBuf {
    dir.join("CiraCode.exe")
}

/// The app's resources, which may sit in a folder named after the commit.
pub fn resources(dir: &Path) -> Option<PathBuf> {
    let found = |base: PathBuf| {
        let app = base.join("resources").join("app");
        app.join("product.json").is_file().then_some(app)
    };
    found(dir.to_path_buf()).or_else(|| {
        std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| found(e.path()))
    })
}

/// Writes the assistant extension, or refreshes it after CiraCLI was updated.
pub fn add_extension(dir: &Path) -> AppResult<()> {
    let app = resources(dir).ok_or_else(|| AppError::Invalid("That CiraCode install is incomplete.".into()))?;
    let target = app.join("extensions").join("ciracli-assistant");
    for (name, content) in EXTENSION {
        let path = target.join(name);
        if std::fs::read_to_string(&path).is_ok_and(|old| old == *content) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, content)?;
    }
    Ok(())
}

/// Runs the unpacked build far enough to report its version.
pub fn health_check(dir: &Path) -> AppResult<()> {
    let cli = dir.join("bin").join("ciracode.cmd");
    if !executable(dir).is_file() || !cli.is_file() || resources(dir).is_none() {
        return Err(AppError::Invalid("The CiraCode download is missing parts of the app.".into()));
    }
    let mut command = Command::new(cli);
    command.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output()?;
    if !output.status.success() || !String::from_utf8_lossy(&output.stdout).contains('.') {
        return Err(AppError::Invalid("The new CiraCode build does not start on this computer.".into()));
    }
    Ok(())
}

/// Makes a checked version the current one.
pub fn activate(root: &Path, version: &str) -> AppResult<Installed> {
    let mut installed = read(root);
    if installed.current.as_deref() != Some(version) {
        installed.previous = installed.current.take();
        installed.current = Some(version.to_string());
    }
    installed.staged = None;
    write(root, &installed)?;
    Ok(installed)
}

/// Goes back to the version before this one.
pub fn roll_back(root: &Path) -> AppResult<Installed> {
    let mut installed = read(root);
    let previous = installed
        .previous
        .take()
        .filter(|v| executable(&version_dir(root, v)).is_file())
        .ok_or_else(|| AppError::Invalid("There is no earlier CiraCode version to go back to.".into()))?;
    installed.current = Some(previous);
    installed.staged = None;
    write(root, &installed)?;
    Ok(installed)
}

/// Removes versions nothing refers to. Call only while CiraCode is closed.
pub fn prune(root: &Path) {
    let installed = read(root);
    let keep = [installed.current, installed.previous, installed.staged];
    let Ok(entries) = std::fs::read_dir(root.join("versions")) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !keep.iter().flatten().any(|v| *v == name) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let _ = std::fs::remove_dir_all(root.join("downloads"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_versions_and_keeps_one_to_go_back_to() {
        let root = std::env::temp_dir().join(format!("ciracli-install-{}", uuid::Uuid::new_v4()));
        for v in ["1.0.0-cira.1", "1.0.0-cira.2", "1.0.0-cira.3"] {
            let app = version_dir(&root, v).join("abc123").join("resources").join("app");
            std::fs::create_dir_all(&app).unwrap();
            std::fs::write(app.join("product.json"), "{}").unwrap();
            std::fs::write(executable(&version_dir(&root, v)), "").unwrap();
        }
        assert!(roll_back(&root).is_err());
        activate(&root, "1.0.0-cira.1").unwrap();
        activate(&root, "1.0.0-cira.2").unwrap();
        let now = activate(&root, "1.0.0-cira.3").unwrap();
        assert_eq!(now.previous.as_deref(), Some("1.0.0-cira.2"));
        prune(&root);
        assert!(!version_dir(&root, "1.0.0-cira.1").exists());
        assert_eq!(roll_back(&root).unwrap().current.as_deref(), Some("1.0.0-cira.2"));

        let dir = version_dir(&root, "1.0.0-cira.2");
        add_extension(&dir).unwrap();
        assert!(resources(&dir).unwrap().join("extensions/ciracli-assistant/themes/dark.json").is_file());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_bundled_extension_is_valid_json() {
        for (name, content) in EXTENSION.iter().filter(|(n, _)| n.ends_with(".json")) {
            serde_json::from_str::<serde_json::Value>(content).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}
