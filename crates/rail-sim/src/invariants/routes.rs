//! Routes: no two on the same rail, each in one piece and ending where it may.

use std::fmt;

use indexmap::{IndexMap, IndexSet};
use rail_core::map::connectivity::link_offset;
use rail_core::timetable::Cell;
use rail_core::track::TrackKind;

use super::{locked_routes_of, routes_of};
use crate::graph::{
    RailGraph, Seg, Step, ends_at_buffers, is_facing_signal, leaves_map, node_at, occ_key_of,
    step_from,
};
use crate::occupancy::train_keys;
use crate::types::{RouteKind, SimState, TrainStatus};

/// why: RailOS releases a lock after two minutes; written out here so the engine's own constant is not trusted.
const LOCK_SECONDS: f64 = 120.0;

pub(super) fn check_conflicts(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    let mut holders: IndexMap<u32, &str> = IndexMap::new();
    for route in routes_of(state) {
        for &seg in &route.segs {
            let key = occ_key_of(graph, seg);
            if let Some(other) = holders.insert(key, &route.id) {
                let id = &route.id;
                out.push(format!("I3: routes {other} and {id} both hold key {key}"));
            }
        }
    }
}

/// why: worked out from the node ids and cells, not with `locked_holder` or
/// `route_keys`, so a bug there that lets a route onto locked track is still
/// caught. A crossed corner is caught by `check_corners`.
pub(super) fn check_locks(
    graph: &RailGraph,
    prev: Option<&SimState>,
    state: &SimState,
    out: &mut Vec<String>,
) {
    for lock in &state.locked_routes {
        let (id, release_at, now) = (&lock.route.id, lock.release_at, state.time);
        if routes_of(state).any(|route| route.id == *id) {
            out.push(format!("I8: locked route {id} is also a set route"));
        }
        if release_at <= now || release_at > now + LOCK_SECONDS {
            out.push(format!(
                "I8: locked route {id} is due at {release_at}, now {now}"
            ));
        }
        for &seg in &lock.route.segs {
            let key = occ_key_of(graph, seg);
            for other in routes_of(state) {
                if other.segs.iter().any(|&s| occ_key_of(graph, s) == key) {
                    out.push(format!(
                        "I8: route {} runs over locked route {id}",
                        other.id
                    ));
                }
            }
            if is_facing_signal(graph, seg) && state.aspects[seg.node] != 0 {
                out.push(format!(
                    "I8: signal {} on locked route {id} is not red",
                    seg.node.0
                ));
            }
        }
    }
    let Some(prev) = prev else { return };
    for route in locked_routes_of(prev) {
        for seg in &route.segs {
            if prev.lies[seg.node] != state.lies[seg.node] {
                out.push(format!(
                    "I8: points {} moved under locked route {}",
                    seg.node.0, route.id
                ));
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum CornerHolder<'a> {
    Train(i64),
    Crashed(i64),
    Route(&'a str),
    Pending(&'a str),
    Locked(&'a str),
}

impl fmt::Display for CornerHolder<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Train(id) | Self::Crashed(id) => write!(f, "train {id}"),
            Self::Route(id) | Self::Pending(id) => write!(f, "route {id}"),
            Self::Locked(id) => write!(f, "locked route {id}"),
        }
    }
}

impl CornerHolder<'_> {
    /// why: a train may reach a corner while a route over it is still setting. The
    /// route is then given up when it comes to commit, as on any other track.
    fn may_cross(self, other: Self) -> bool {
        let is_pending = |holder| matches!(holder, Self::Pending(_));
        let is_set = |holder| matches!(holder, Self::Route(_) | Self::Locked(_));
        match (self, other) {
            (Self::Crashed(_), Self::Crashed(_)) => true,
            (a, b) => (is_pending(a) || is_pending(b)) && !is_set(a) && !is_set(b),
        }
    }
}

/// A corner between four cells, in half cells, and whether the track over it rises.
struct Corner {
    at: (i32, i32),
    rising: bool,
}

/// why: worked out from where the cells are, not from `graph.diagonals`, so a
/// corner that `build_graph` misses is still caught. `None` off a joined diagonal.
fn corner_of(graph: &RailGraph, seg: Seg, link: u8) -> Option<Corner> {
    let (dx, dy) = link_offset(link).filter(|&(dx, dy)| dx != 0 && dy != 0)?;
    let node = &graph[seg.node];
    let Cell { gx, gy } = node.cell;
    let beyond = Cell {
        gx: gx + dx,
        gy: gy + dy,
    };
    let beyond = node_at(graph, beyond).filter(|_| node.dead_end != Some(link))?;
    let joined = step_from(graph, seg.node, link)?.node == beyond;
    joined.then_some(Corner {
        at: (gx * 2 + dx, gy * 2 + dy),
        rising: dx == dy,
    })
}

pub(super) fn check_corners(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    let trains = state.trains.iter().map(|train| {
        let holder = match train.status {
            TrainStatus::Crashed => CornerHolder::Crashed(train.id.0),
            _ => CornerHolder::Train(train.id.0),
        };
        (holder, &train.segs)
    });
    let routes = state
        .routes
        .iter()
        .map(|route| (CornerHolder::Route(&route.id), &route.segs));
    let pending = state.pending.iter().map(|pending| {
        let route = &pending.route;
        (CornerHolder::Pending(&route.id), &route.segs)
    });
    let locked =
        locked_routes_of(state).map(|route| (CornerHolder::Locked(&route.id), &route.segs));

    type Side<'a> = IndexMap<(i32, i32), IndexSet<CornerHolder<'a>>>;
    let (mut rising, mut falling) = (Side::new(), Side::new());
    for (holder, segs) in trains.chain(routes).chain(pending).chain(locked) {
        for &seg in segs {
            for link in [seg.entry, seg.exit] {
                if let Some(corner) = corner_of(graph, seg, link) {
                    let side = if corner.rising {
                        &mut rising
                    } else {
                        &mut falling
                    };
                    side.entry(corner.at).or_default().insert(holder);
                }
            }
        }
    }
    for (at, ups) in &rising {
        for &a in ups {
            for &b in falling.get(at).into_iter().flatten() {
                if a != b && !a.may_cross(b) {
                    let (x, y) = (f64::from(at.0) / 2.0, f64::from(at.1) / 2.0);
                    out.push(format!("I5: {a} and {b} cross at the corner {x},{y}"));
                }
            }
        }
    }
}

/// why: a route is taken away under a train as it runs on, and cancelled when it runs on the wrong way, so only an automatic route may have a train on it.
pub(super) fn check_none_under_train(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    let occupied = train_keys(graph, &state.trains);
    for route in state.routes.iter().chain(locked_routes_of(state)) {
        let mut keys = route.segs.iter().map(|&seg| occ_key_of(graph, seg));
        if route.kind != RouteKind::Auto && keys.any(|key| occupied.has(key)) {
            let id = &route.id;
            out.push(format!("I4: route {id} still holds track under a train"));
        }
    }
}

/// why: a train or a cut that takes cells out of the middle would leave the ones behind it held for ever.
pub(super) fn check_joined(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    for route in routes_of(state).chain(locked_routes_of(state)) {
        for (i, (before, seg)) in route.segs.iter().zip(route.segs.iter().skip(1)).enumerate() {
            let onto = Step {
                node: seg.node,
                entry: seg.entry,
            };
            if step_from(graph, before.node, before.exit) != Some(onto) {
                let (id, j) = (&route.id, i + 1);
                out.push(format!("I4: route {id} segments {i}→{j} do not join"));
            }
        }
    }
}

pub(super) fn check_departures(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    let exits: IndexSet<u32> = state.departures.iter().map(|d| d.exit.0).collect();
    if exits.len() != state.departures.len() {
        let exits = state.departures.iter().map(|d| d.exit.0.to_string());
        let exits = exits.collect::<Vec<_>>().join(", ");
        out.push(format!("I4: two departures are kept for one exit: {exits}"));
    }
    for departure in &state.departures {
        let exit = departure.exit;
        let kept = state.routes.iter().any(|route| {
            route.kind == RouteKind::Auto && route.segs.last().is_some_and(|s| s.node == exit)
        });
        if !kept {
            out.push(format!(
                "I4: a departure is kept at {} with no route",
                exit.0
            ));
        }
        if graph[exit].kind != TrackKind::Exit {
            out.push(format!(
                "I4: a train left at node {}, which is not an exit",
                exit.0
            ));
        }
        let [yellow, double_yellow, green] = departure.clears_at;
        if !(yellow < double_yellow && double_yellow < green) {
            out.push(format!(
                "I4: signals before exit {} clear out of order",
                exit.0
            ));
        }
    }
}

/// Whether the next cell after `last` is a signal that faces a train coming off it.
fn signal_ahead(graph: &RailGraph, last: Seg) -> bool {
    let Some(step) = step_from(graph, last.node, last.exit) else {
        return false;
    };
    let beyond = &graph[step.node];
    beyond.signal_exit.is_some_and(|exit| {
        let mut paths = beyond.paths.iter();
        paths.any(|p| p.entry == step.entry && p.exit == exit)
    })
}

const fn kind_name(kind: RouteKind) -> &'static str {
    match kind {
        RouteKind::Auto => "auto",
        RouteKind::Preferred => "preferred",
        RouteKind::Unrestricted => "unrestricted",
    }
}

/// why: an automatic or preferred route stops short of a signal or at an exit
/// or buffers, and an automatic one also starts at a signal or an exit. A
/// preferred route loses its rear to a passing train, so only its end is checked.
pub(super) fn check_ends(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    for route in &state.routes {
        if route.kind == RouteKind::Unrestricted {
            continue;
        }
        let id = &route.id;
        let (Some(&first), Some(&last)) = (route.segs.first(), route.segs.last()) else {
            out.push(format!("I6: route {id} holds no segments"));
            continue;
        };
        if !(leaves_map(graph, last) || ends_at_buffers(graph, last) || signal_ahead(graph, last)) {
            let kind = kind_name(route.kind);
            out.push(format!("I6: {kind} route {id} does not end at a signal"));
        }
        let starts_validly =
            is_facing_signal(graph, first) || graph[first.node].dead_end == Some(first.entry);
        if route.kind == RouteKind::Auto && !starts_validly {
            out.push(format!(
                "I6: automatic route {id} does not start at a signal"
            ));
        }
    }
}
