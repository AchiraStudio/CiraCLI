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

/// CiraCode is the web server build: its own Node.js running `out/server-main.js`.
pub fn server_command(dir: &Path) -> Command {
    let mut command = Command::new(dir.join("node.exe"));
    command.arg(dir.join("out").join("server-main.js"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

pub fn complete(dir: &Path) -> bool {
    ["node.exe", "out/server-main.js", "product.json"].iter().all(|part| dir.join(part).is_file())
}

/// Writes the assistant extension, or refreshes it after CiraCLI was updated.
pub fn add_extension(dir: &Path) -> AppResult<()> {
    if !complete(dir) {
        return Err(AppError::Invalid("That CiraCode install is incomplete.".into()));
    }
    let target = dir.join("extensions").join("ciracli-assistant");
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

/// The script that lets CiraCLI's title bar share a row with the editor's.
const SHELL: &str = include_str!("../../../ciracode/shell.js");
const PAGE: &str = "out/vs/code/browser/workbench/workbench.html";

/// Adds that script to CiraCode's page, or refreshes it after CiraCLI was updated.
pub fn add_shell(dir: &Path) -> AppResult<()> {
    use std::hash::{Hash, Hasher};
    let page = dir.join(PAGE);
    let html = std::fs::read_to_string(&page)?;
    // The browser keeps built files for a year, so a new script needs a new address.
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    SHELL.hash(&mut hasher);
    let tag = format!(
        "<script src=\"{{{{WORKBENCH_WEB_BASE_URL}}}}/out/ciracli-shell.js?v={:x}\"></script>",
        hasher.finish()
    );
    std::fs::write(dir.join("out").join("ciracli-shell.js"), SHELL)?;
    if html.contains(&tag) {
        return Ok(());
    }
    let kept: String = html.split_inclusive('\n').filter(|line| !line.contains("ciracli-shell.js")).collect();
    let end = kept.rfind("</html>").ok_or_else(|| AppError::Invalid("CiraCode's page is not as expected.".into()))?;
    std::fs::write(&page, format!("{}{tag}\n{}", &kept[..end], &kept[end..]))?;
    Ok(())
}

/// Runs the unpacked build far enough to report its version.
pub fn health_check(dir: &Path) -> AppResult<()> {
    if !complete(dir) {
        return Err(AppError::Invalid("The CiraCode download is missing parts of the app.".into()));
    }
    let output = server_command(dir).arg("--version").output()?;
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
        .filter(|v| complete(&version_dir(root, v)))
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
            let dir = version_dir(&root, v);
            std::fs::create_dir_all(dir.join("out")).unwrap();
            for part in ["node.exe", "out/server-main.js", "product.json"] {
                std::fs::write(dir.join(part), "").unwrap();
            }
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
        assert!(dir.join("extensions/ciracli-assistant/themes/dark.json").is_file());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn adds_the_shell_script_to_the_page_once() {
        let dir = std::env::temp_dir().join(format!("ciracli-shell-{}", uuid::Uuid::new_v4()));
        let page = dir.join(PAGE);
        std::fs::create_dir_all(page.parent().unwrap()).unwrap();
        std::fs::write(&page, "<html>\n<body></body>\n<script src=\"old/ciracli-shell.js?v=1\"></script>\n</html>\n").unwrap();
        add_shell(&dir).unwrap();
        add_shell(&dir).unwrap();
        let html = std::fs::read_to_string(&page).unwrap();
        assert_eq!(html.matches("ciracli-shell.js").count(), 1);
        assert!(html.contains("{{WORKBENCH_WEB_BASE_URL}}/out/ciracli-shell.js?v="));
        assert!(html.ends_with("</html>\n"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_bundled_extension_is_valid_json() {
        for (name, content) in EXTENSION.iter().filter(|(n, _)| n.ends_with(".json")) {
            serde_json::from_str::<serde_json::Value>(content).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}
