//! Windows-1252 text handling for RailOS `.rly` and `.ttb` files.

use crate::js;

/// why: RailOS files are in the Windows character set, which is Latin-1 except for these 32 bytes from 0x80.
const WINDOWS_CHARACTERS: [char; 32] = [
    '\u{20ac}', '\u{0081}', '\u{201a}', '\u{0192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02c6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008d}', '\u{017d}', '\u{008f}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02dc}', '\u{2122}', '\u{0161}', '\u{203a}', '\u{0153}', '\u{009d}', '\u{017e}', '\u{0178}',
];

const FIRST_WINDOWS_BYTE: u32 = 0x80;

fn byte_of(ch: char) -> Option<u8> {
    let code = u32::from(ch);
    if code < FIRST_WINDOWS_BYTE || (0xa0..=0xff).contains(&code) {
        return u8::try_from(code).ok();
    }
    let index = WINDOWS_CHARACTERS.iter().position(|&c| c == ch)?;
    u8::try_from(FIRST_WINDOWS_BYTE + index as u32).ok()
}

/// Decodes raw bytes from a RailOS file (Windows-1252, matching WHATWG `TextDecoder("latin1")`).
pub fn decode_railos_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        let ch = if (0x80..=0x9f).contains(&byte) {
            WINDOWS_CHARACTERS
                .get(usize::from(byte - 0x80))
                .copied()
                .unwrap_or(char::from(byte))
        } else {
            char::from(byte)
        };
        out.push(ch);
    }
    out
}

/// Encodes text into RailOS bytes (Windows-1252), replacing unsupported characters with `?`.
pub fn encode_railos_text(text: &str) -> Vec<u8> {
    text.chars().map(|ch| byte_of(ch).unwrap_or(b'?')).collect()
}

/// why: a NUL would end the entry, and RailOS refuses a file with other control characters.
pub(super) fn known_characters(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch < ' ' || ch == '\u{007f}' {
                ' '
            } else if byte_of(ch).is_none() {
                '?'
            } else {
                ch
            }
        })
        .collect()
}

/// Matches JavaScript's `\s` character class used by RailOS regexes.
pub(super) fn is_js_space(ch: char) -> bool {
    ch == '\u{feff}' || (ch.is_whitespace() && ch != '\u{85}')
}

/// Replaces every match of JavaScript regex `/\s*([,;])\s*/g` and returns the resulting string.
pub(super) fn map_delimiters(text: &str, mut emit: impl FnMut(char, &mut String)) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_ws = String::new();
    let mut after_delim = false;

    for ch in text.chars() {
        if is_js_space(ch) {
            if !after_delim {
                pending_ws.push(ch);
            }
        } else if ch == ',' || ch == ';' {
            pending_ws.clear();
            emit(ch, &mut out);
            after_delim = true;
        } else {
            after_delim = false;
            out.push_str(&pending_ws);
            pending_ws.clear();
            out.push(ch);
        }
    }

    if !after_delim {
        out.push_str(&pending_ws);
    }
    out
}

/// why: a comma or semicolon would end the field early.
pub(super) fn plain_text(text: &str) -> String {
    let known = known_characters(text);
    let replaced = map_delimiters(&known, |_, out| out.push(' '));
    js::trim(&replaced).to_owned()
}
