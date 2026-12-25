//! How many platforms each named place has.

use indexmap::{IndexMap, IndexSet};

use crate::map::connectivity::neighbor_through_link;
use crate::map::{RailMap, TrackId};
use crate::timetable::track_name;

/// why: up, left, right and down. RailOS does not follow a platform round a diagonal.
const STRAIGHT_LINKS: [u8; 4] = [1, 3, 5, 7];

fn straight_neighbours(map: &RailMap, id: TrackId) -> impl Iterator<Item = TrackId> {
    STRAIGHT_LINKS.into_iter().filter_map(move |link| {
        let track = map.track(id)?;
        if !track.has_link(link) && !track.is_terminus_dead_end(link) {
            return None;
        }
        neighbor_through_link(map, id, link)
    })
}

/// why: as RailOS counts them, tracks with one name that are joined in a straight line are one platform.
pub fn count_platforms(map: &RailMap) -> IndexMap<String, usize> {
    let name_of: IndexMap<TrackId, &str> = map
        .tracks()
        .filter_map(|(id, _)| Some((id, track_name(map, id)?)))
        .collect();
    let mut counts = IndexMap::new();
    let mut counted = IndexSet::new();
    for (&start, &name) in &name_of {
        if counted.contains(&start) {
            continue;
        }
        *counts.entry(name.to_owned()).or_insert(0) += 1;
        let mut pending = vec![start];
        while let Some(id) = pending.pop() {
            counted.insert(id);
            pending.extend(
                straight_neighbours(map, id)
                    .filter(|next| name_of.get(next) == Some(&name) && !counted.contains(next)),
            );
        }
    }
    counts
}
