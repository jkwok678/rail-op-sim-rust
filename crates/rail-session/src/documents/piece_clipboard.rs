//! A copied piece of railway as text, which is how it crosses from one window to another.

use rail_core::map::{MapPiece, RailMap, SerializedMap};
use serde_json::{Value, json};

use super::MAX_DOCUMENT_BYTES;

/// why: tells a piece from whatever else is on the clipboard.
const MARKER: &str = "rail-op-sim/piece";

/// The piece as text, or `None` if it cannot be written.
pub fn piece_to_text(piece: &MapPiece) -> Option<String> {
    let contents = serde_json::to_value(&piece.contents).ok()?;
    let entry = json!({
        "marker": MARKER,
        "width": piece.width,
        "height": piece.height,
        "contents": contents,
    });
    Some(entry.to_string())
}

/// why: only the area under the piece is cleared for it, so track outside its
/// size would land on what is there. Labels may lie anywhere.
fn fits_its_size(piece: &MapPiece) -> bool {
    let contents = &piece.contents;
    let inside = |x: f64, y: f64| {
        let below = |size: i32, at: f64| at.fract() == 0.0 && at >= 0.0 && at < f64::from(size);
        below(piece.width, x) && below(piece.height, y)
    };
    let at = |x: i32, y: i32| inside(f64::from(x), f64::from(y));
    contents
        .tracks
        .iter()
        .all(|track| at(track.x, track.y) && track.linked_to.is_none_or(|[x, y]| inside(x, y)))
        && contents.named_locations.iter().all(|e| at(e.x, e.y))
        && contents.concourses.iter().all(|e| at(e.x, e.y))
        && contents.parapets.iter().all(|e| at(e.x, e.y))
}

/// The piece that `text` holds. Anything can be on a clipboard, so whatever is
/// not a piece that can be placed is nothing.
pub fn piece_from_text(text: &str) -> Option<MapPiece> {
    if u64::try_from(text.len()).map_or(true, |length| length > MAX_DOCUMENT_BYTES) {
        return None;
    }
    let entry: Value = serde_json::from_str(text).ok()?;
    if entry.get("marker")?.as_str()? != MARKER {
        return None;
    }
    let size = |key: &str| {
        let size = i32::try_from(entry.get(key)?.as_i64()?).ok()?;
        (size > 0).then_some(size)
    };
    let contents = SerializedMap::parse(&entry.get("contents")?.to_string()).ok()?;
    let piece = MapPiece {
        width: size("width")?,
        height: size("height")?,
        contents,
    };
    if !fits_its_size(&piece) {
        return None;
    }
    // why: the schema checks shapes, not that the parts fit together.
    RailMap::from_serialized(&piece.contents).ok()?;
    Some(piece)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece() -> MapPiece {
        let map = RailMap::from_yaml(include_str!(
            "../../../../test-data/Lea Valley.railway.yaml"
        ))
        .unwrap();
        let mut contents = map.to_serialized();
        contents.tracks.clear();
        contents.named_locations.clear();
        contents.concourses.clear();
        contents.parapets.clear();
        contents.texts.clear();
        contents.pictures = None;
        contents.home = None;
        MapPiece {
            width: 3,
            height: 2,
            contents,
        }
    }

    #[test]
    fn a_piece_comes_back_from_its_text() {
        let piece = piece();
        assert_eq!(
            piece_from_text(&piece_to_text(&piece).unwrap()),
            Some(piece)
        );
    }

    #[test]
    fn rubbish_is_ignored() {
        let text = piece_to_text(&piece()).unwrap();
        for bad in [
            "",
            "hello",
            "{}",
            "[1]",
            &text.replace(MARKER, "something else"),
            &text.replace("\"width\":3", "\"width\":0"),
            &text.replace("\"width\":3", "\"width\":\"3\""),
            &text.replace("\"tracks\":[]", "\"tracks\":7"),
        ] {
            assert_eq!(piece_from_text(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_piece_larger_than_it_says_is_refused() {
        let map = RailMap::from_yaml(include_str!(
            "../../../../test-data/Lea Valley.railway.yaml"
        ))
        .unwrap();
        let mut piece = piece();
        piece.contents.tracks = map.to_serialized().tracks.into_iter().take(1).collect();
        for track in &mut piece.contents.tracks {
            track.x = 3;
            track.y = 0;
            track.linked_to = None;
        }
        assert_eq!(piece_from_text(&piece_to_text(&piece).unwrap()), None);
    }
}
