//! Where two JSON values first differ.

use serde_json::Value;

use crate::canonical::Canonical;

const SHOWN: usize = 120;

/// The first place `got` is not what the trace says, named by its path, or `None`.
pub fn first_difference(want: &Value, got: &Value, path: &str) -> Option<String> {
    match (want, got) {
        (Value::Object(w), Value::Object(g)) => {
            let missing = g.keys().filter(|key| !w.contains_key(*key));
            w.keys().chain(missing).find_map(|key| {
                let path = format!("{path}.{key}");
                differ(w.get(key), g.get(key), &path)
            })
        }
        (Value::Array(w), Value::Array(g)) => (0..w.len().max(g.len()))
            .find_map(|i| differ(w.get(i), g.get(i), &format!("{path}.{i}"))),
        (Value::Number(w), Value::Number(g)) => {
            // why: compared as JavaScript numbers, in which `1` and `1.0` are one value and `0` and `-0` are two.
            let same = w.as_f64().map(f64::to_bits) == g.as_f64().map(f64::to_bits);
            (!same).then(|| told(Some(want), Some(got), path))
        }
        _ => (want != got).then(|| told(Some(want), Some(got), path)),
    }
}

fn differ(want: Option<&Value>, got: Option<&Value>, path: &str) -> Option<String> {
    match (want, got) {
        (Some(want), Some(got)) => first_difference(want, got, path),
        _ => Some(told(want, got, path)),
    }
}

fn told(want: Option<&Value>, got: Option<&Value>, path: &str) -> String {
    format!(
        "{path}: the trace has {}, the engine gives {}",
        shown(want),
        shown(got)
    )
}

fn shown(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return "nothing".to_owned();
    };
    let mut canonical = Canonical::default();
    match canonical.write(value) {
        Ok(text) => String::from_utf8_lossy(text).chars().take(SHOWN).collect(),
        Err(error) => error.to_string(),
    }
}

#[cfg(test)]
mod tests;
