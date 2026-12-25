//! Plays a sound file with what the system already has.

use std::{
    io,
    path::Path,
    process::{Command, Stdio},
};

#[cfg(target_os = "macos")]
fn players(file: &Path) -> Vec<Command> {
    let mut player = Command::new("/usr/bin/afplay");
    player.arg(file);
    vec![player]
}

#[cfg(target_os = "windows")]
fn players(file: &Path) -> Vec<Command> {
    let mut player = Command::new("powershell");
    // why: the path goes by the environment, so nothing in it is read as part of the script.
    player
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
        ])
        .arg("(New-Object Media.SoundPlayer $env:RAIL_SOUND).PlaySync()")
        .env("RAIL_SOUND", file);
    vec![player]
}

/// PulseAudio and PipeWire first, then bare ALSA.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn players(file: &Path) -> Vec<Command> {
    ["paplay", "pw-play", "aplay"]
        .into_iter()
        .map(|name| {
            let mut player = Command::new(name);
            player.arg(file);
            player
        })
        .collect()
}

/// Plays a WAV file, and returns when it has been played.
pub fn play(file: &Path) -> io::Result<()> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "There is nothing to play it with.");
    for mut player in players(file) {
        let status = player
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match status {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last = io::Error::other(format!("The player ended with {status}.")),
            Err(error) => last = error,
        }
    }
    Err(last)
}
