use super::super::pieces::{Piece, piece_of};

/// why: a .ttb is NUL-separated entries (start time, services and comments, end).
pub fn ttb(entries: &[&str]) -> String {
    let mut parts = Vec::with_capacity(entries.len() + 2);
    parts.push("06:00");
    parts.extend_from_slice(entries);
    parts.push("");
    parts.join("\0")
}

#[derive(Debug, Clone)]
pub struct ActiveInput {
    pub tv: i64,
    pub tag: i64,
    pub h: i64,
    pub v: i64,
    pub partner: Option<i64>,
    pub lengths: [i64; 2],
    pub speeds: [i64; 2],
    pub location_name: String,
    pub active_name: String,
    pub marker: String,
}

impl ActiveInput {
    pub fn simple(tv: i64, tag: i64, h: i64, v: i64) -> Self {
        Self {
            tv,
            tag,
            h,
            v,
            partner: None,
            lengths: [100, 100],
            speeds: [100, 100],
            location_name: String::new(),
            active_name: String::new(),
            marker: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct InactiveInput {
    pub tag: i64,
    pub h: i64,
    pub v: i64,
    pub name: String,
}

impl InactiveInput {
    pub fn simple(tag: i64, h: i64, v: i64) -> Self {
        Self {
            tag,
            h,
            v,
            name: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TextInput {
    pub x: i64,
    pub y: i64,
    pub text: String,
    pub font: String,
    pub size: i64,
    /// why: as the file has it: 0xBBGGRR.
    pub colour: i64,
    pub style: i64,
}

impl TextInput {
    pub fn simple(x: i64, y: i64, text: impl Into<String>) -> Self {
        Self {
            x,
            y,
            text: text.into(),
            font: "Arial".to_owned(),
            size: 10,
            colour: 0,
            style: 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PrefDirInput {
    pub tv: i64,
    pub e_link: i64,
    pub x_link: i64,
}

#[derive(Debug, Clone)]
pub struct PictureInput {
    pub file: String,
    pub h: i64,
    pub v: i64,
}

impl PictureInput {
    pub fn simple(file: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            h: 0,
            v: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RlyParts {
    pub active: Vec<ActiveInput>,
    pub inactive: Vec<InactiveInput>,
    pub texts: Vec<TextInput>,
    pub pref_dirs: Vec<PrefDirInput>,
    pub home: [i64; 2],
    pub graphics: Vec<PictureInput>,
}

fn active_lines(el: &ActiveInput) -> Vec<String> {
    let mut lines = vec![
        el.tv.to_string(),
        el.tag.to_string(),
        el.h.to_string(),
        el.v.to_string(),
    ];
    let piece = piece_of(el.tag);
    if piece == Piece::Gap {
        lines.push("0".to_owned());
        lines.push(el.partner.unwrap_or(-1).to_string());
    }
    if piece == Piece::Signal || piece == Piece::Points {
        lines.push("0".to_owned());
    }
    if piece == Piece::Signal {
        lines.push("0".to_owned());
    }
    lines.push(el.lengths[0].to_string());
    lines.push(el.lengths[1].to_string());
    lines.push(el.speeds[0].to_string());
    lines.push(el.speeds[1].to_string());
    lines.push(el.location_name.clone());
    lines.push(el.active_name.clone());
    lines.push(el.marker.clone());
    lines
}

pub fn build_rly(parts: &RlyParts) -> String {
    let mut lines = vec![
        "v2.0".to_owned(),
        parts.home[0].to_string(),
        parts.home[1].to_string(),
        parts.active.len().to_string(),
        format!(
            "**Active elements**{}",
            if parts.graphics.is_empty() { "" } else { "1" }
        ),
    ];
    for el in &parts.active {
        lines.extend(active_lines(el));
    }
    lines.push(parts.inactive.len().to_string());
    lines.push("**Inactive elements**".to_owned());
    for (idx, el) in parts.inactive.iter().enumerate() {
        lines.push(idx.to_string());
        lines.push(el.tag.to_string());
        lines.push(el.h.to_string());
        lines.push(el.v.to_string());
        lines.push(el.name.clone());
        lines.push(String::new());
    }
    lines.push(parts.texts.len().to_string());
    for t in &parts.texts {
        lines.push(t.x.to_string());
        lines.push(t.y.to_string());
        lines.push(t.text.clone());
        lines.push(t.font.clone());
        lines.push(t.size.to_string());
        lines.push(t.colour.to_string());
        lines.push("0".to_owned());
        lines.push(t.style.to_string());
    }
    lines.push(parts.pref_dirs.len().to_string());
    for (idx, p) in parts.pref_dirs.iter().enumerate() {
        lines.push(idx.to_string());
        lines.push(p.tv.to_string());
        lines.push(p.e_link.to_string());
        lines.push("0".to_owned());
        lines.push(p.x_link.to_string());
        lines.push("0".to_owned());
        lines.push("0".to_owned());
        lines.push("0".to_owned());
        lines.push("0".to_owned());
        lines.push("0".to_owned());
        lines.push("1".to_owned());
        lines.push(String::new());
    }
    if !parts.graphics.is_empty() {
        lines.push(parts.graphics.len().to_string());
        for pic in &parts.graphics {
            lines.push(pic.file.clone());
            lines.push(pic.h.to_string());
            lines.push(pic.v.to_string());
        }
    }
    lines.join("\n")
}
