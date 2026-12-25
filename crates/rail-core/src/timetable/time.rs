//! Times on the timetable's clock.

use crate::js;

/// why: seconds since 00:00 on day one, and not wrapped at a day, so an
/// overnight arrival stays greater than its departure. Wrapping would make
/// "arrives before it departs" look like "arrives the next morning". The engine
/// steps in tenths, so it is not a whole number.
pub type SimTime = f64;

/// why: the wall-clock face wraps here; a `SimTime` value does not.
pub const SECONDS_PER_DAY: f64 = 24.0 * 60.0 * 60.0;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidTimeError(pub String);

/// why: hours past 23 are carried, not wrapped, so `25:10` stays the next day's
/// 01:10 and a timetable's times stay in order.
pub fn parse_sim_time(text: &str) -> Result<SimTime, InvalidTimeError> {
    try_parse_sim_time(text).ok_or_else(|| {
        InvalidTimeError(format!(
            "\"{text}\" is not a time — expected HH:MM or HH:MM:SS."
        ))
    })
}

/// why: live input is incomplete, so a bad string is nothing rather than an error.
pub fn try_parse_sim_time(text: &str) -> Option<SimTime> {
    let mut parts = js::trim(text).split(':');
    let hours = digits(parts.next()?, 1..=3)?;
    let minutes = sixtieths(parts.next()?)?;
    let seconds = match parts.next() {
        Some(part) => sixtieths(part)?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(f64::from(hours * 3600 + minutes * 60 + seconds))
}

fn digits(text: &str, length: std::ops::RangeInclusive<usize>) -> Option<u32> {
    let all_digits = text.bytes().all(|b| b.is_ascii_digit());
    if !all_digits || !length.contains(&text.len()) {
        return None;
    }
    text.parse().ok()
}

fn sixtieths(text: &str) -> Option<u32> {
    digits(text, 2..=2).filter(|&n| n < 60)
}

struct Clock {
    hours: f64,
    minutes: f64,
    seconds: f64,
}

fn clock(time: f64) -> Clock {
    let total = f64::max(0.0, js::round(time));
    Clock {
        hours: (total / 3600.0).floor(),
        minutes: ((total % 3600.0) / 60.0).floor(),
        seconds: total % 60.0,
    }
}

/// why: hours keep counting past 24 so the text round-trips through
/// `parse_sim_time`. A station clock uses `format_wall_clock`.
pub fn format_sim_time(time: SimTime, with_seconds: bool) -> String {
    let two = |n: f64| format!("{:0>2}", js::number_to_string(n));
    let Clock {
        hours,
        minutes,
        seconds,
    } = clock(time);
    let (hh, mm) = (two(hours), two(minutes));
    if with_seconds {
        format!("{hh}:{mm}:{}", two(seconds))
    } else {
        format!("{hh}:{mm}")
    }
}

/// why: a station clock has no memory of the day, so 25:10 reads as 01:10.
pub fn format_wall_clock(time: SimTime, with_seconds: bool) -> String {
    let wrapped = ((time % SECONDS_PER_DAY) + SECONDS_PER_DAY) % SECONDS_PER_DAY;
    format_sim_time(wrapped, with_seconds)
}

/// why: 0 is the timetable's first day.
pub fn day_offset(time: SimTime) -> f64 {
    (time / SECONDS_PER_DAY).floor()
}

pub fn format_duration(seconds: f64) -> String {
    let Clock {
        hours,
        minutes,
        seconds,
    } = clock(seconds);
    let [h, m, s] = [hours, minutes, seconds].map(js::number_to_string);
    match (hours > 0.0, minutes > 0.0, seconds > 0.0) {
        (true, true, _) => format!("{h}h {m}m"),
        (true, false, _) => format!("{h}h"),
        (false, true, true) => format!("{m}m {s}s"),
        (false, true, false) => format!("{m}m"),
        (false, false, _) => format!("{s}s"),
    }
}
