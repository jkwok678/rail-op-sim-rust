//! The beep of a new warning.

use std::{
    cell::Cell,
    f64::consts::TAU,
    path::PathBuf,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use crate::{operate::Sound, platform, settings::write_atomic};

/// why: RailOS `Display->WarningLog` calls `Beep(1000, 200)` three times (DisplayUnit.cpp:539).
const BEEP_HZ: f64 = 1000.0;
const BEEP_MS: u32 = 200;
const BEEPS: u32 = 3;
/// why: Windows `Beep` leaves a hair of silence between calls, which keeps three tones from running into one.
const GAP_MS: u32 = 50;
const RAMP_MS: u32 = 10;
const LEVEL: f64 = 0.15;
const RATE: u32 = 44_100;

/// How long the three take, during which another warning adds nothing.
pub const LENGTH: Duration = Duration::from_millis((BEEPS * (BEEP_MS + GAP_MS)) as u64);

fn samples_in(ms: u32) -> u32 {
    RATE / 100 * ms / 10
}

/// The three beeps as a mono 16 bit WAV file.
pub fn wav() -> Vec<u8> {
    let (beep, ramp) = (samples_in(BEEP_MS), samples_in(RAMP_MS));
    let period = samples_in(BEEP_MS + GAP_MS);
    let data = BEEPS * period * 2;
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    // why: plain PCM, one channel.
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&(RATE * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&data.to_le_bytes());
    for at in 0..BEEPS * period {
        let within = at % period;
        let level = if within < beep {
            LEVEL * (f64::from(within.min(beep - within)) / f64::from(ramp)).min(1.0)
        } else {
            0.0
        };
        let turns = f64::from(within) * BEEP_HZ / f64::from(RATE);
        // why: the level is under one, so the sample is within range.
        let sample = ((turns * TAU).sin() * level * f64::from(i16::MAX)) as i16;
        file.extend_from_slice(&sample.to_le_bytes());
    }
    file
}

/// Beeps no more often than the beeps are long.
pub struct Beeper {
    busy_until: Cell<Option<Instant>>,
    now: Box<dyn Fn() -> Instant>,
    play: Box<dyn Fn()>,
}

impl Beeper {
    pub fn new(now: impl Fn() -> Instant + 'static, play: impl Fn() + 'static) -> Self {
        Self {
            busy_until: Cell::new(None),
            now: Box::new(now),
            play: Box::new(play),
        }
    }
}

impl Sound for Beeper {
    fn beep(&self) {
        let now = (self.now)();
        if self.busy_until.get().is_some_and(|until| now < until) {
            return;
        }
        self.busy_until.set(Some(now + LENGTH));
        (self.play)();
    }
}

fn wav_file() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("rail-op-sim").join("warning.wav"))
}

/// why: a machine with no sound, or nowhere to keep the file, is left silent rather than stopped.
fn play() {
    let _ = thread::Builder::new()
        .name("warning-sound".to_owned())
        .spawn(|| {
            let Some(file) = wav_file() else {
                return;
            };
            let sound = wav();
            let written = std::fs::read(&file).is_ok_and(|held| held == sound)
                || write_atomic(&file, &sound).is_ok();
            if written {
                let _ = platform::sound::play(&file);
            }
        });
}

/// The system's own player, off the main thread.
pub fn system_sound() -> Rc<dyn Sound> {
    Rc::new(Beeper::new(Instant::now, play))
}
