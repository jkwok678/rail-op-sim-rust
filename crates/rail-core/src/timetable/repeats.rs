//! Times and headcodes of a service's later runs.

use super::service_refs::headcode_of;
use super::text::split_tail;
use super::types::Service;
use crate::js;

/// why: `interval_minutes` is minutes and the clock is seconds.
pub fn repeat_offset(service: &Service, repeat: i64) -> f64 {
    repeat as f64 * service.repeat.map_or(0.0, |r| r.interval_minutes) * 60.0
}

/// why: RailOS advances the last two digits of the four-character headcode,
/// wrapping at 100, and leaves the ref unchanged when those digits are not a number.
pub fn repeat_headcode(service: &Service, repeat: i64) -> String {
    let headcode = headcode_of(&service.reference);
    let step = service.repeat.map_or(0.0, |r| r.headcode_increment as f64) * repeat as f64;
    let (stem, digits) = split_tail(headcode, 2);
    match leading_number(digits) {
        Some(tail) if step != 0.0 => {
            let number = js::number_to_string((f64::from(tail) + step) % 100.0);
            format!("{stem}{number:0>2}")
        }
        _ => headcode.to_owned(),
    }
}

/// `Number.parseInt`, for the end of a headcode.
///
/// why: it stops at the first character that is not a digit, so `1A` counts as 1.
fn leading_number(text: &str) -> Option<i32> {
    let text = text.trim_start();
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let end = unsigned
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(unsigned.len());
    let number: i32 = unsigned.get(..end)?.parse().ok()?;
    Some(if text.starts_with('-') {
        -number
    } else {
        number
    })
}

/// why: linked services meet run by run, so one with other repeats, or none, leaves some runs without a partner.
pub fn repeats_alike(a: &Service, b: &Service) -> bool {
    a.repeat == b.repeat
}
