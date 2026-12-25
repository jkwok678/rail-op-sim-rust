//! Recording an edit as data, so that it can be undone and done again.

use super::rail_map::RailMap;
use super::store::Change;

/// The slots an edit touched and what was in them, which is all it takes to put them back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EditRecord(Vec<Change>);

impl EditRecord {
    /// Whether the edit changed nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl RailMap {
    /// Runs `edit` and says what would undo it. Do not call [`RailMap::clear_all`] within.
    pub fn recording<R>(&mut self, edit: impl FnOnce(&mut Self) -> R) -> (R, EditRecord) {
        let outer = self.recording.replace(Vec::new());
        let result = edit(self);
        let changes = std::mem::replace(&mut self.recording, outer).unwrap_or_default();
        // why: an edit inside another belongs to that one as well.
        if let Some(outer) = &mut self.recording {
            outer.extend(changes.iter().cloned());
        }
        (result, EditRecord(changes))
    }

    /// Puts back what an edit changed, and returns what would do the edit again.
    ///
    /// why: slots go back as they were, with nothing checked again, so a preferred
    /// direction cannot be pruned while its neighbour is still missing.
    pub fn put_back(&mut self, record: EditRecord) -> EditRecord {
        let mut again = Vec::with_capacity(record.0.len());
        for change in record.0.into_iter().rev() {
            again.push(self.store.apply(change));
        }
        EditRecord(again)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::{Subtype, TrackData, TrackKind};

    fn piece(kind: TrackKind) -> TrackData {
        TrackData::new(Subtype::of_kind(kind)[0])
    }

    #[test]
    fn an_edit_is_undone_and_done_again() {
        let mut map = RailMap::new();
        map.set_image_size(1.0);
        map.add_track(piece(TrackKind::Straight), 0, 0).unwrap();
        let before = map.to_serialized();
        let (_, record) = map.recording(|map| {
            map.add_track(piece(TrackKind::Straight), 1, 0).unwrap();
            map.delete_element(0, 0);
        });
        let after = map.to_serialized();
        assert_ne!(before, after);
        let again = map.put_back(record);
        assert_eq!(map.to_serialized(), before);
        let back = map.put_back(again);
        assert_eq!(map.to_serialized(), after);
        map.put_back(back);
        assert_eq!(map.to_serialized(), before);
        assert!(map.has_track_at(0, 0) && !map.has_track_at(1, 0));
    }

    #[test]
    fn setting_what_is_already_there_records_nothing() {
        let mut map = RailMap::new();
        let id = map.add_track(piece(TrackKind::Straight), 0, 0).unwrap();
        let speed = map.track(id).unwrap().main_speed;
        let ((), record) = map.recording(|map| map.set_main_speed(id, speed));
        assert!(record.is_empty());
    }
}
