use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use regex::Regex;
use tauri::{AppHandle, Manager};

pub fn bin_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("bin");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn local_binary_name() -> &'static str {
    if cfg!(windows) {
        "cloudflared.exe"
    } else {
        "cloudflared"
    }
}

pub fn find_cloudflared(app: &AppHandle) -> Option<PathBuf> {
    let bin_name = local_binary_name();
    // 1. Bundled Tauri sidecar next to the main executable
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sidecar = dir.join(bin_name);
            if sidecar.is_file() {
                return Some(sidecar);
            }
        }
    }
    // 2. Resource directory fallback
    if let Ok(res) = app.path().resource_dir() {
        let bundled = res.join(bin_name);
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    // 3. User app-data bin directory
    if let Ok(dir) = bin_dir(app) {
        let local = dir.join(bin_name);
        if local.is_file() {
            return Some(local);
        }
    }
    // 4. System PATH
    let path_var = std::env::var_os("PATH")?;
    for folder in std::env::split_paths(&path_var) {
        let candidate = folder.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn download_url() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe"),
        ("windows", "x86") => Ok("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-386.exe"),
        ("macos", "aarch64") => Ok("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-darwin-arm64.tgz"),
        ("macos", "x86_64") => Ok("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-darwin-amd64.tgz"),
        ("linux", "x86_64") => Ok("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64"),
        ("linux", "aarch64") => Ok("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-arm64"),
        (os, arch) => Err(format!("Unsupported platform for auto-install: {os}/{arch}")),
    }
}

pub fn install_cloudflared(app: &AppHandle) -> Result<PathBuf, String> {
    let url = download_url()?;
    let dir = bin_dir(app)?;
    let dest = dir.join(local_binary_name());
    let tmp = dir.join(format!("{}.part", local_binary_name()));

    let resp = ureq::get(url)
        .call()
        .map_err(|e| format!("Failed to download cloudflared: {e}"))?;

    if url.ends_with(".tgz") {
        let tgz_path = dir.join("cloudflared.tgz");
        {
            let mut reader = resp.into_body().into_reader();
            let mut file = std::fs::File::create(&tgz_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
        }
        let status = Command::new("tar")
            .args(["-xzf", tgz_path.to_string_lossy().as_ref(), "-C", dir.to_string_lossy().as_ref()])
            .status()
            .map_err(|e| format!("Failed to extract cloudflared archive: {e}"))?;
        let _ = std::fs::remove_file(&tgz_path);
        if !status.success() || !dest.is_file() {
            return Err("Failed to extract cloudflared binary".into());
        }
    } else {
        {
            let mut reader = resp.into_body().into_reader();
            let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
        }
        if dest.exists() {
            let _ = std::fs::remove_file(&dest);
        }
        std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dest).map_err(|e| e.to_string())?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dest, perms).map_err(|e| e.to_string())?;
    }

    Ok(dest)
}

pub fn kill_tunnel_child(child: &mut Child) {
    let pid = child.id();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// How long a new address may take to appear before it is shown regardless.
const GO_LIVE_LIMIT: Duration = Duration::from_secs(240);

/// Reports the public address once it works, and the tunnel closing or failing.
///
/// cloudflared prints the address well before it exists in DNS. A browser that
/// opens it in that gap gets "site not found", and its resolver keeps that
/// answer for a long time, so the address is held back until it resolves.
pub fn spawn_quick_tunnel<F>(bin: &Path, port: u16, on_update: F) -> Result<Child, String>
where
    F: Fn(Option<String>, &str, Option<String>) + Send + Sync + 'static,
{
    let mut cmd = Command::new(bin);
    cmd.args(["tunnel", "--url", &format!("http://127.0.0.1:{port}"), "--no-autoupdate"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd.spawn().map_err(|e| format!("Failed to launch cloudflared: {e}"))?;
    // cloudflared logs everything, the address included, to stderr.
    let stderr = child.stderr.take().ok_or("cloudflared has no output")?;
    let on_update = Arc::new(on_update);
    let registered = Arc::new(AtomicBool::new(false));
    let closed = Arc::new(AtomicBool::new(false));
    std::thread::spawn(move || {
        let mut announced = false;
        let mut last_error = None;
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if line.contains("Registered tunnel connection") {
                registered.store(true, Ordering::SeqCst);
            } else if let Some(url) = public_address(&line) {
                if !announced {
                    announced = true;
                    on_update(None, "publishing", None);
                    let (on_update, registered, closed) = (on_update.clone(), registered.clone(), closed.clone());
                    std::thread::spawn(move || go_live(url, &registered, &closed, &*on_update));
                }
            } else if line.contains(" ERR ") || line.contains("failed") {
                last_error = Some(line);
            }
        }
        closed.store(true, Ordering::SeqCst);
        let why = last_error.unwrap_or_else(|| "cloudflared stopped".into());
        on_update(None, "error", Some(why));
    });

    Ok(child)
}

fn go_live(url: String, registered: &AtomicBool, closed: &AtomicBool, on_update: &dyn Fn(Option<String>, &str, Option<String>)) {
    let host = url.trim_start_matches("https://").to_string();
    let began = Instant::now();
    loop {
        std::thread::sleep(Duration::from_secs(3));
        if closed.load(Ordering::SeqCst) {
            return;
        }
        let connected = registered.load(Ordering::SeqCst);
        if connected && resolves(&host) {
            return on_update(Some(url), "connected", None);
        }
        if began.elapsed() > GO_LIVE_LIMIT {
            return match connected {
                // Public DNS may be unreachable from here while the link is fine elsewhere.
                true => on_update(Some(url), "connected", None),
                false => on_update(
                    None,
                    "error",
                    Some("cloudflared could not connect to Cloudflare. A firewall may be blocking port 7844.".into()),
                ),
            };
        }
    }
}

/// Asks public resolvers over HTTPS, leaving this computer's DNS cache alone.
fn resolves(host: &str) -> bool {
    ["https://1.1.1.1/dns-query", "https://8.8.8.8/resolve"].iter().any(|resolver| {
        ureq::get(format!("{resolver}?type=A&name={host}"))
            .header("accept", "application/dns-json")
            .config()
            .timeout_global(Some(Duration::from_secs(5)))
            .build()
            .call()
            .ok()
            .and_then(|mut r| r.body_mut().read_to_string().ok())
            .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
            .is_some_and(|v| v["Answer"].as_array().is_some_and(|a| !a.is_empty()))
    })
}

fn public_address(line: &str) -> Option<String> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https://([a-z0-9-]+)\.trycloudflare\.com").unwrap());
    // Failure messages name Cloudflare's own `api.` host.
    let found = ADDRESS.captures(line)?;
    (&found[1] != "api").then(|| found[0].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_tunnel_address_and_not_cloudflares_api() {
        assert_eq!(
            public_address("INF |  https://calm-blue-fox.trycloudflare.com  |").as_deref(),
            Some("https://calm-blue-fox.trycloudflare.com")
        );
        assert_eq!(public_address("ERR Post \"https://api.trycloudflare.com/tunnel\": timeout"), None);
    }
}
