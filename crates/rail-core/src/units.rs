//! Speeds and lengths in the units shown to the user.

use crate::js;

const YARDS_PER_CHAIN: f64 = 22.0;
const CHAINS_PER_MILE: f64 = 80.0;
const METRES_PER_YARD: f64 = 0.9144;
const KM_PER_MILE: f64 = 1.609_344;

pub fn round1(n: f64) -> f64 {
    js::round(n * 10.0) / 10.0
}

pub fn kmh_to_mph(kmh: f64) -> f64 {
    round1(kmh / KM_PER_MILE)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Imperial {
    pub miles: f64,
    pub chains: f64,
    pub yards: f64,
}

pub fn metres_to_imperial(m: f64) -> Imperial {
    let total_yards = m / METRES_PER_YARD;
    let total_chains = total_yards / YARDS_PER_CHAIN;
    let miles = (total_chains / CHAINS_PER_MILE).floor();
    let chains = (total_chains % CHAINS_PER_MILE).floor();
    let yards = round1((total_chains - miles * CHAINS_PER_MILE - chains) * YARDS_PER_CHAIN);

    Imperial {
        miles,
        chains,
        yards,
    }
}

pub fn format_imperial_length(m: f64) -> String {
    let Imperial {
        miles,
        chains,
        yards,
    } = metres_to_imperial(m);
    let mut parts = Vec::new();
    if miles > 0.0 {
        parts.push(format!("{} mi", js::number_to_string(miles)));
    }
    if chains > 0.0 || miles > 0.0 {
        parts.push(format!("{} ch", js::number_to_string(chains)));
    }
    parts.push(format!("{} yd", js::number_to_string(yards)));
    parts.join(" ")
}

#[cfg(test)]
mod tests;
