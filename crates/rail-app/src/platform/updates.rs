//! Platform-specific HTTP fetch and browser opening for update checks.

#[cfg(unix)]
use std::io::Read as _;
#[cfg(any(unix, target_os = "windows"))]
use std::process::{Command, Stdio};

/// why: `latest.json` is a few kilobytes; cap reads so a bad response cannot exhaust memory.
#[cfg(unix)]
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
#[cfg(unix)]
const MAX_STDERR_BYTES: u64 = 1024;

fn require_https(url: &str) -> Result<(), String> {
    if url.starts_with("https://") && !url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        Ok(())
    } else {
        Err("Only HTTPS URLs are allowed for updates.".to_owned())
    }
}

#[cfg(target_os = "macos")]
const CURL_BIN: &str = "/usr/bin/curl";
#[cfg(all(unix, not(target_os = "macos")))]
const CURL_BIN: &str = "curl";

/// Fetches a release manifest over HTTPS using the system `curl`.
///
/// Intended to be called from a background thread.
#[cfg(unix)]
pub fn fetch_manifest(url: &str) -> Result<String, String> {
    require_https(url)?;
    let mut child = Command::new(CURL_BIN)
        .args([
            "-fsSL",
            "--max-time",
            "10",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Could not start curl to check for updates.".to_owned())?;

    let mut body = Vec::new();
    let read_result = match child.stdout.take() {
        Some(stdout) => stdout
            .take((MAX_MANIFEST_BYTES + 1) as u64)
            .read_to_end(&mut body),
        None => return Err("Could not read the update response.".to_owned()),
    };

    if body.len() > MAX_MANIFEST_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        return Err("The update manifest is unexpectedly large.".to_owned());
    }

    let mut err_buf = Vec::new();
    if let Some(stderr) = child.stderr.take() {
        let _ = stderr.take(MAX_STDERR_BYTES).read_to_end(&mut err_buf);
    }

    let status = child
        .wait()
        .map_err(|_| "Failed while checking for updates.".to_owned())?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&err_buf);
        let detail = detail.trim();
        let message = if detail.is_empty() {
            "Could not reach the release server.".to_owned()
        } else {
            format!("Could not check for updates: {}", one_line(detail))
        };
        return Err(message);
    }

    read_result.map_err(|_| "Could not read the update response.".to_owned())?;
    String::from_utf8(body).map_err(|_| "The update manifest was not valid UTF-8.".to_owned())
}

#[cfg(unix)]
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(not(unix))]
pub fn fetch_manifest(url: &str) -> Result<String, String> {
    require_https(url)?;
    Err("Automatic update checks are not available on this platform.".to_owned())
}

/// Opens an HTTPS URL in the user's default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    require_https(url)?;
    open_command(url)
}

#[cfg(target_os = "macos")]
fn open_command(url: &str) -> Result<(), String> {
    run_opener(Command::new("/usr/bin/open").arg(url))
}

#[cfg(target_os = "linux")]
fn open_command(url: &str) -> Result<(), String> {
    run_opener(Command::new("xdg-open").arg(url))
}

#[cfg(target_os = "windows")]
fn open_command(url: &str) -> Result<(), String> {
    run_opener(Command::new("cmd").args(["/C", "start", "", url]))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn open_command(_url: &str) -> Result<(), String> {
    Err("Opening links is not supported on this platform.".to_owned())
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn run_opener(cmd: &mut Command) -> Result<(), String> {
    let status = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "Could not open the link in your browser.".to_owned())?;
    if status.success() {
        Ok(())
    } else {
        Err("Could not open the link in your browser.".to_owned())
    }
}
