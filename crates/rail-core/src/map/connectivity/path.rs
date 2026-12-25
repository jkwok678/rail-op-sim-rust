//! Finding the way between two pieces, and setting or clearing its preferred directions.

use std::collections::BTreeMap;

use super::{neighbor_at_link, portal_mouth_link};
use crate::map::{RailMap, TrackId};
use crate::min_heap::MinHeap;
use crate::track::{
    LINK_CENTRE, PreferredDirection, Track, TrackKind, is_traversable_link_pair, opposite_link,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PathOptions {
    /// why: section selection is direction-agnostic; preferred directions record an actual travel direction.
    pub respect_one_way: bool,
}

#[derive(Debug, Clone, Copy)]
struct PathNode {
    track: TrackId,
    /// why: the start has no entry link unless its arrow gives it one.
    entry: Option<u8>,
    /// Its place in `Search::reached`.
    prev: Option<usize>,
    steps: usize,
    bends: usize,
}

struct Search<'a> {
    map: &'a RailMap,
    options: PathOptions,
    reached: Vec<PathNode>,
    settled: BTreeMap<TrackId, Vec<Option<u8>>>,
}

type Queue<F> = MinHeap<(usize, PathNode), F>;

impl Search<'_> {
    fn is_settled(&self, track: TrackId, entry: Option<u8>) -> bool {
        let entries = self.settled.get(&track);
        entries.is_some_and(|entries| entries.contains(&entry))
    }

    fn can_enter(&self, track: &Track, entry: u8) -> bool {
        if !track.has_link(entry) && !track.is_terminus_dead_end(entry) {
            return false;
        }
        !self.options.respect_one_way
            || track
                .subtype()
                .directed_flow()
                .is_none_or(|flow| entry == flow.entry)
    }

    fn can_leave(&self, node: PathNode, track: &Track, exit: u8) -> bool {
        node.entry.is_none_or(|entry| {
            is_traversable_link_pair(track.subtype(), entry, exit, self.options.respect_one_way)
        })
    }

    fn push<F>(&mut self, queue: &mut Queue<F>, node: PathNode)
    where
        F: Fn(&(usize, PathNode), &(usize, PathNode)) -> bool,
    {
        queue.push((self.reached.len(), node));
        self.reached.push(node);
    }

    /// The step from a node out through `exit`, if the track there can be entered.
    fn step(
        &self,
        (at, from): (usize, PathNode),
        exit: u8,
        to: TrackId,
        entry: u8,
    ) -> Option<PathNode> {
        let track = self.map.track(from.track)?;
        if !self.can_leave(from, track, exit)
            || !self.can_enter(self.map.track(to)?, entry)
            || self.is_settled(to, Some(entry))
        {
            return None;
        }
        let straight = from.entry.is_none_or(|entry| opposite_link(entry) == exit);
        Some(PathNode {
            track: to,
            entry: Some(entry),
            prev: Some(at),
            steps: from.steps + 1,
            bends: from.bends + usize::from(!straight),
        })
    }

    fn through_link(&self, from: (usize, PathNode), link: u8) -> Option<PathNode> {
        let track = self.map.track(from.1.track)?;
        if link == LINK_CENTRE || !track.has_link(link) {
            return None;
        }
        let neighbor = neighbor_at_link(self.map, track, link)?;
        self.step(from, link, neighbor, opposite_link(link))
    }

    /// why: a portal hop leaves by this mouth and arrives by the partner's; the same mouth both ways is a U-turn and is rejected.
    fn through_portal(&self, from: (usize, PathNode)) -> Option<PathNode> {
        let mouth = portal_mouth_link(self.map.track(from.1.track)?)?;
        let partner = self.map.linked_partner(from.1.track)?;
        let partner_mouth = portal_mouth_link(self.map.track(partner)?)?;
        self.step(from, mouth, partner, partner_mouth)
    }

    fn path_to(&self, goal: PathNode) -> Vec<TrackId> {
        let back = |node: &PathNode| self.reached.get(node.prev?).copied();
        let mut path: Vec<TrackId> = std::iter::successors(Some(goal), back)
            .map(|node| node.track)
            .collect();
        path.reverse();
        path
    }
}

/// why: fewest tracks, then fewest bends, so a route runs straight through points instead of around a loop.
pub fn find_path_between(
    map: &RailMap,
    start: TrackId,
    end: TrackId,
    options: PathOptions,
) -> Option<Vec<TrackId>> {
    if start == end {
        return Some(vec![start]);
    }
    // why: a one-way start can only be left by its arrow, so the seed is that entry rather than unconstrained.
    let arrow = map.track(start)?.subtype().directed_flow();
    let entry = arrow
        .filter(|_| options.respect_one_way)
        .map(|flow| flow.entry);

    let mut search = Search {
        map,
        options,
        reached: Vec::new(),
        settled: BTreeMap::new(),
    };
    let mut queue = MinHeap::new(|(_, a): &(usize, PathNode), (_, b): &(usize, PathNode)| {
        (a.steps, a.bends) < (b.steps, b.bends)
    });
    let seed = PathNode {
        track: start,
        entry,
        prev: None,
        steps: 0,
        bends: 0,
    };
    search.push(&mut queue, seed);

    while let Some(current) = queue.pop() {
        let (_, node) = current;
        if node.track == end {
            return Some(search.path_to(node));
        }
        if search.is_settled(node.track, node.entry) {
            continue;
        }
        let entries = search.settled.entry(node.track).or_default();
        entries.push(node.entry);
        for link in 0..=8 {
            if let Some(next) = search.through_link(current, link) {
                search.push(&mut queue, next);
            }
        }
        if let Some(next) = search.through_portal(current) {
            search.push(&mut queue, next);
        }
    }
    None
}

/// why: railway-dot-exe directs a preferred-direction endpoint from the opposite slot; a portal is not a terminus, so it stays unset.
fn endpoint_other_link(track: &Track, known: u8) -> Option<u8> {
    match *track.subtype().links() {
        [a, b] => [a, b].into_iter().find(|&link| link != known),
        [_] => (track.kind() != TrackKind::Linked).then(|| opposite_link(known)),
        ref links => {
            let mut partners = links.iter().copied().filter(|&link| {
                link != known && is_traversable_link_pair(track.subtype(), known, link, false)
            });
            let only = partners.next();
            only.filter(|_| partners.next().is_none())
        }
    }
}

fn link_toward(map: &RailMap, from: TrackId, to: TrackId) -> Option<u8> {
    let track = map.track(from)?;
    if map.linked_partner(from) == Some(to) {
        return portal_mouth_link(track);
    }
    (0..=8).find(|&link| link != LINK_CENTRE && neighbor_at_link(map, track, link) == Some(to))
}

/// why: the UI previews the exact legs a gesture will change, not whole cells — a switch spur is not on the route.
pub fn resolve_path_directions(map: &RailMap, path: &[TrackId]) -> Vec<Option<PreferredDirection>> {
    let toward = |from: TrackId, to: Option<&TrackId>| link_toward(map, from, *to?);
    let leg = |(i, &id): (usize, &TrackId)| {
        let prev = i.checked_sub(1).and_then(|before| path.get(before));
        let next = path.get(i + 1);
        let track = map.track(id)?;
        let (entry, exit) = match (prev.is_some(), next.is_some()) {
            (true, true) => (toward(id, prev)?, toward(id, next)?),
            (false, true) => {
                let exit = toward(id, next)?;
                (endpoint_other_link(track, exit)?, exit)
            }
            (true, false) => {
                let entry = toward(id, prev)?;
                (entry, endpoint_other_link(track, entry)?)
            }
            (false, false) => return None,
        };
        Some(PreferredDirection { entry, exit })
    };
    path.iter().enumerate().map(leg).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferredDirectionResult {
    pub path: Vec<TrackId>,
    pub applied: usize,
    pub unassigned: usize,
    /// why: nothing was written, so the caller keeps the gesture open until the user clicks past the switch.
    pub facing_switch_endpoint: bool,
}

pub fn set_preferred_directions_along_path(
    map: &mut RailMap,
    start: TrackId,
    end: TrackId,
) -> Option<PreferredDirectionResult> {
    let path = one_way_path(map, start, end)?;
    let legs = resolve_path_directions(map, &path);
    let unset_switch = |leg: Option<&Option<PreferredDirection>>, id: Option<&TrackId>| {
        let track = id.and_then(|&id| map.track(id));
        leg == Some(&None) && track.is_some_and(|t| t.kind() == TrackKind::Switch)
    };
    if path.len() > 1
        && (unset_switch(legs.first(), path.first()) || unset_switch(legs.last(), path.last()))
    {
        return Some(PreferredDirectionResult {
            applied: 0,
            unassigned: path.len(),
            facing_switch_endpoint: true,
            path,
        });
    }

    let mut applied = 0;
    for (&id, leg) in path.iter().zip(legs) {
        if let Some(leg) = leg
            && map.add_preferred_direction(id, leg.entry, leg.exit)
        {
            applied += 1;
        }
    }
    Some(PreferredDirectionResult {
        applied,
        unassigned: path.len() - applied,
        facing_switch_endpoint: false,
        path,
    })
}

fn one_way_path(map: &RailMap, start: TrackId, end: TrackId) -> Option<Vec<TrackId>> {
    let options = PathOptions {
        respect_one_way: true,
    };
    find_path_between(map, start, end, options)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferredDirectionRemovalResult {
    pub path: Vec<TrackId>,
    pub removed: usize,
    pub untouched: usize,
}

/// why: a two-way stretch is one route, so either direction clears both, while a crossing spur stays.
pub fn clear_preferred_directions_along_path(
    map: &mut RailMap,
    start: TrackId,
    end: TrackId,
) -> Option<PreferredDirectionRemovalResult> {
    let path = one_way_path(map, start, end)?;
    let legs = resolve_path_directions(map, &path);
    let mut removed = 0;
    for (&id, leg) in path.iter().zip(legs) {
        let Some(PreferredDirection { entry, exit }) = leg else {
            continue;
        };
        let forward = map.remove_preferred_direction(id, entry, exit);
        let backward = map.remove_preferred_direction(id, exit, entry);
        if forward || backward {
            removed += 1;
        }
    }
    Some(PreferredDirectionRemovalResult {
        removed,
        untouched: path.len() - removed,
        path,
    })
}
