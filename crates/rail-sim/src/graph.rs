//! The railway as the engine sees it: a node for each piece of track.
//!
//! why: built once when operation starts and never changed. The editor's map is
//! mutable; lies, aspects, routes and occupancy live in the sim state, by node.

use std::ops::{Index, IndexMut};

use indexmap::IndexMap;
use rail_core::enums::StraightType;
use rail_core::map::connectivity::{expected_entry_on_neighbor, neighbor_through_link};
use rail_core::map::{RailMap, TrackId};
use rail_core::timetable::{Cell, cell_to_location, location_to_cell, track_location};
use rail_core::track::{
    LINK_CENTRE, PreferredDirection, Rail, Subtype, Track, TrackKind, opposite_link,
};
use serde::{Deserialize, Serialize};

/// why: nine neighbour slots, RailOS links 0–8, packed per node in `RailGraph::next`.
pub const LINKS_PER_NODE: usize = 9;

/// A node of one graph, by its place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub u32);

impl NodeId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// One value for each node.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PerNode<T>(pub Vec<T>);

impl<T> Index<NodeId> for PerNode<T> {
    type Output = T;

    /// why: an id from another graph is a programming error, not an empty cell.
    fn index(&self, id: NodeId) -> &T {
        match self.0.get(id.index()) {
            Some(value) => value,
            None => unreachable!("node {} is not in this graph", id.0),
        }
    }
}

impl<T> IndexMut<NodeId> for PerNode<T> {
    fn index_mut(&mut self, id: NodeId) -> &mut T {
        match self.0.get_mut(id.index()) {
            Some(value) => value,
            None => unreachable!("node {} is not in this graph", id.0),
        }
    }
}

/// One way over one node, from the link it is entered by to the link it is left by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Seg {
    pub node: NodeId,
    pub entry: u8,
    pub exit: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub node: NodeId,
    pub entry: u8,
}

/// The rail of a node, by its place in `GraphNode::rails`.
///
/// why: a dead-end cell's own path is not one of its rails, and has `OWN_PATH`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RailIndex(pub i32);

impl RailIndex {
    pub const OWN_PATH: Self = Self(-1);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphPath {
    pub entry: u8,
    pub exit: u8,
    pub length_m: f64,
    pub speed_kmh: f64,
    pub rail: RailIndex,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GraphNode {
    pub id: NodeId,
    pub cell: Cell,
    pub kind: TrackKind,
    pub subtype: Subtype,
    pub rails: Vec<Rail>,
    pub paths: Vec<GraphPath>,
    /// why: the rail a switch lies on with no route set, so a trailing move still has a way out.
    pub default_lie: RailIndex,
    pub signal_exit: Option<u8>,
    /// why: 0 when this node is not a signal; otherwise how many aspects it can show.
    pub signal_aspects: i32,
    pub dead_end: Option<u8>,
    pub location: Option<String>,
    pub preferred: Vec<PreferredDirection>,
    /// why: one key per rail. Two trains may share a cell only on a flyover,
    /// whose rails are grade separated; everywhere else the whole cell is one key.
    pub occ_keys: [u32; 2],
    /// Its place in `RailGraph::crossings`.
    pub crossing: Option<usize>,
}

/// why: RailOS links parallel crossings whose cells touch, and their barriers
/// move together. `nodes` runs top to bottom, then left to right.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelCrossing {
    pub nodes: Vec<NodeId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RailGraph {
    pub nodes: PerNode<GraphNode>,
    pub by_cell: IndexMap<Cell, NodeId>,
    pub locations: IndexMap<String, Vec<NodeId>>,
    /// why: `None` where the link runs off the railway. Stride is `LINKS_PER_NODE`.
    pub next: Vec<Option<Step>>,
    pub crossings: Vec<LevelCrossing>,
    /// why: two diagonals can cross at the corner between four cells and share
    /// none of them, so each has a key of its own. The two keys differ only in
    /// their last bit. Laid out like `next`, and `None` at every other link.
    pub diagonals: Vec<Option<u32>>,
}

impl Index<NodeId> for RailGraph {
    type Output = GraphNode;

    fn index(&self, id: NodeId) -> &GraphNode {
        &self.nodes[id]
    }
}

/// Where a link of a node is kept in `RailGraph::next` and `RailGraph::diagonals`.
fn slot(node: NodeId, link: u8) -> usize {
    node.index() * LINKS_PER_NODE + usize::from(link)
}

pub fn step_from(graph: &RailGraph, node: NodeId, link: u8) -> Option<Step> {
    graph.next.get(slot(node, link)).copied().flatten()
}

pub fn node_at(graph: &RailGraph, cell: Cell) -> Option<NodeId> {
    graph.by_cell.get(&cell).copied()
}

pub fn path_of(graph: &RailGraph, seg: Seg) -> Option<&GraphPath> {
    let mut paths = graph[seg.node].paths.iter();
    paths.find(|p| p.entry == seg.entry && p.exit == seg.exit)
}

pub fn seg_length(graph: &RailGraph, seg: Seg) -> f64 {
    path_of(graph, seg).map_or(0.0, |path| path.length_m)
}

pub fn occ_key_of(graph: &RailGraph, seg: Seg) -> u32 {
    let [first, second] = graph[seg.node].occ_keys;
    match path_of(graph, seg).map(|path| path.rail) {
        None | Some(RailIndex(..=0)) => first,
        Some(RailIndex(1)) => second,
        Some(RailIndex(2..)) => unreachable!("node {} has no such rail", seg.node.0),
    }
}

/// The crossed diagonals this track touches.
pub fn diagonal_keys_of(graph: &RailGraph, seg: Seg) -> impl Iterator<Item = u32> + use<> {
    let key = |link| graph.diagonals.get(slot(seg.node, link)).copied().flatten();
    [key(seg.entry), key(seg.exit)].into_iter().flatten()
}

pub fn place_name(node: &GraphNode) -> String {
    match &node.location {
        Some(name) => name.clone(),
        None => format!("({}, {})", node.cell.gx, node.cell.gy),
    }
}

pub const fn crossing_diagonal(key: u32) -> u32 {
    key ^ 1
}

pub fn is_facing_signal(graph: &RailGraph, seg: Seg) -> bool {
    graph[seg.node].signal_exit == Some(seg.exit)
}

pub fn leaves_map(graph: &RailGraph, seg: Seg) -> bool {
    let node = &graph[seg.node];
    node.kind == TrackKind::Exit && node.dead_end == Some(seg.exit)
}

pub fn ends_at_buffers(graph: &RailGraph, seg: Seg) -> bool {
    let node = &graph[seg.node];
    node.kind == TrackKind::Buffer && node.dead_end == Some(seg.exit)
}

/// why: the map is only read. Operation must not mutate the editor's document.
pub fn build_graph(map: &RailMap) -> RailGraph {
    let mut tracks: Vec<(TrackId, &Track)> = map.tracks().collect();
    tracks.sort_by_key(|(_, track)| (track.y, track.x));

    let ids: IndexMap<TrackId, NodeId> = (0..)
        .zip(&tracks)
        .map(|(id, &(track, _))| (track, NodeId(id)))
        .collect();

    let mut nodes = PerNode(Vec::with_capacity(tracks.len()));
    let mut by_cell = IndexMap::with_capacity(tracks.len());
    let mut locations: IndexMap<String, Vec<NodeId>> = IndexMap::new();
    for (&(track_id, track), &id) in tracks.iter().zip(ids.values()) {
        let node = build_node(map, track_id, track, id);
        // why: no cell names a track that is not squarely in one.
        if cell_to_location(map, node.cell) == Some((track.x, track.y)) {
            by_cell.insert(node.cell, id);
        }
        if let Some(name) = &node.location {
            locations.entry(name.clone()).or_default().push(id);
        }
        nodes.0.push(node);
    }

    let next: Vec<Option<Step>> = tracks
        .iter()
        .flat_map(|&(id, track)| (0..=8).map(move |link| (id, track, link)))
        .map(|(id, track, link)| resolve_step(map, id, track, link, &ids))
        .collect();

    let has_crossing: PerNode<bool> =
        PerNode(tracks.iter().map(|(_, t)| t.has_level_crossing()).collect());
    let crossings = group_crossings(&mut nodes, &by_cell, &has_crossing);
    let diagonals = find_crossed_diagonals(&nodes, &by_cell, &next);

    RailGraph {
        nodes,
        by_cell,
        locations,
        next,
        crossings,
        diagonals,
    }
}

const UP_LEFT: u8 = 0;
const UP_RIGHT: u8 = 2;

fn beside(cell: Cell, dx: i32, dy: i32) -> Option<Cell> {
    Some(Cell {
        gx: cell.gx.checked_add(dx)?,
        gy: cell.gy.checked_add(dy)?,
    })
}

fn find_crossed_diagonals(
    nodes: &PerNode<GraphNode>,
    by_cell: &IndexMap<Cell, NodeId>,
    next: &[Option<Step>],
) -> Vec<Option<u32>> {
    let mut keys: Vec<Option<u32>> = vec![None; next.len()];
    // why: linked track is joined to its pair, not to the cell its open side faces.
    let joined = |from: Option<Cell>, link: u8, to: Option<Cell>| -> Option<[usize; 2]> {
        let a = *by_cell.get(&from?)?;
        let b = *by_cell.get(&to?)?;
        let step = next.get(slot(a, link)).copied().flatten()?;
        let joins = step.node == b && nodes[a].dead_end != Some(link);
        joins.then(|| [slot(a, link), slot(b, opposite_link(link))])
    };
    // why: past every rail's own key, and even, so that a pair differs only in its last bit.
    let keys_from = (0..).skip(nodes.0.len()).map(|pair: u32| pair * 2);
    let corners = nodes.0.iter().filter_map(|&GraphNode { cell, .. }| {
        let rising = joined(Some(cell), UP_RIGHT, beside(cell, 1, 1))?;
        let falling = joined(beside(cell, 1, 0), UP_LEFT, beside(cell, 0, 1))?;
        Some((rising, falling))
    });
    for ((rising, falling), key) in corners.zip(keys_from) {
        for (slots, key) in [(rising, key), (falling, crossing_diagonal(key))] {
            for at in slots {
                if let Some(held) = keys.get_mut(at) {
                    *held = Some(key);
                }
            }
        }
    }
    keys
}

/// why: the road runs below a horizontal track and to the right of a vertical
/// one. A diagonal crossing has no neighbour, so it stands alone.
fn road_neighbour(subtype: Subtype, cell: Cell) -> Option<Cell> {
    match subtype {
        Subtype::Straight(StraightType::StraightH) => beside(cell, 0, 1),
        Subtype::Straight(StraightType::StraightV) => beside(cell, 1, 0),
        _ => None,
    }
}

/// why: nodes are sorted top to bottom, then left to right, so walking the road
/// from the first cell of a crossing finds the rest in order.
fn group_crossings(
    nodes: &mut PerNode<GraphNode>,
    by_cell: &IndexMap<Cell, NodeId>,
    has_crossing: &PerNode<bool>,
) -> Vec<LevelCrossing> {
    let mut crossings = Vec::new();
    for first in (0..).map(NodeId).take(nodes.0.len()) {
        if !has_crossing[first] || nodes[first].crossing.is_some() {
            continue;
        }
        let GraphNode { subtype, cell, .. } = nodes[first];
        let place = Some(crossings.len());
        nodes[first].crossing = place;
        let mut members = vec![first];
        let mut road = road_neighbour(subtype, cell);
        while let Some(cell) = road {
            let Some(&id) = by_cell.get(&cell) else { break };
            if !has_crossing[id] || nodes[id].subtype != subtype {
                break;
            }
            nodes[id].crossing = place;
            members.push(id);
            road = road_neighbour(subtype, cell);
        }
        crossings.push(LevelCrossing { nodes: members });
    }
    crossings
}

fn resolve_step(
    map: &RailMap,
    id: TrackId,
    track: &Track,
    link: u8,
    ids: &IndexMap<TrackId, NodeId>,
) -> Option<Step> {
    if link == LINK_CENTRE || !(track.has_link(link) || track.is_terminus_dead_end(link)) {
        return None;
    }
    let neighbour_id = neighbor_through_link(map, id, link)?;
    let neighbour = map.track(neighbour_id)?;
    let entry = expected_entry_on_neighbor(track, link, neighbour)?;
    let reachable = neighbour.has_link(entry) || neighbour.is_terminus_dead_end(entry);
    let node = *ids.get(&neighbour_id)?;
    reachable.then_some(Step { node, entry })
}

fn build_node(map: &RailMap, track_id: TrackId, track: &Track, id: NodeId) -> GraphNode {
    let subtype = track.subtype();
    let kind = track.kind();
    let rails = subtype.rails();
    let dead_end = dead_end_of(track);
    let own_key = id.0 * 2;
    GraphNode {
        id,
        cell: location_to_cell(map, track.x, track.y),
        kind,
        subtype,
        paths: paths_of(track, &rails, dead_end),
        default_lie: (0..)
            .zip(&rails)
            .find(|(_, rail)| !rail.secondary)
            .map_or(RailIndex(0), |(i, _)| RailIndex(i)),
        rails,
        signal_exit: subtype.signal_facing_exit(),
        signal_aspects: track.aspect().unwrap_or(0).max(0),
        dead_end,
        location: track_location(map, track_id).map(str::to_owned),
        preferred: track.preferred_directions().to_vec(),
        occ_keys: match kind {
            TrackKind::Flyover => [own_key, own_key + 1],
            _ => [own_key, own_key],
        },
        crossing: None,
    }
}

fn dead_end_of(track: &Track) -> Option<u8> {
    let &[link] = track.subtype().links() else {
        return None;
    };
    let across = opposite_link(link);
    track.is_terminus_dead_end(across).then_some(across)
}

fn paths_of(track: &Track, rails: &[Rail], dead_end: Option<u8>) -> Vec<GraphPath> {
    let both_ways = |a: u8, b: u8, secondary: bool, rail: RailIndex| {
        let (length_m, speed_kmh) = if secondary {
            (track.secondary_length(), track.secondary_speed())
        } else {
            (track.main_length, track.main_speed)
        };
        [(a, b), (b, a)].map(|(entry, exit)| GraphPath {
            entry,
            exit,
            length_m,
            speed_kmh,
            rail,
        })
    };
    if let Some(dead_end) = dead_end {
        return both_ways(
            opposite_link(dead_end),
            dead_end,
            false,
            RailIndex::OWN_PATH,
        )
        .to_vec();
    }
    (0..)
        .zip(rails)
        .flat_map(|(i, rail)| both_ways(rail.a, rail.b, rail.secondary, RailIndex(i)))
        .collect()
}

#[cfg(test)]
mod tests;
