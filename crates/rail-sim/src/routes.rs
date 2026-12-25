//! Setting routes, moving points, and giving track back as trains use it.
//!
//! why: a route starts on its entry signal's cell and stops short of the end
//! signal, so two routes never share a rail. An automatic route may not pass
//! over a level crossing: the barriers must come down for each train, which
//! only a route set for that train does.

mod finding;
mod points;
mod releasing;
mod search;
mod setting;

use rail_core::track::TrackKind;

use crate::graph::{GraphNode, RailGraph, RailIndex, Seg, is_facing_signal};
use crate::occupancy::next_seg;
use crate::types::{CommandResult, Route, RouteKind, SimState};

pub use finding::check_route_start;
pub use points::toggle_points;
pub use releasing::{
    cancel_fouled_routes, cancel_on_wrong_entry, drop_single_cells, forget_departure,
    release_on_reversal, release_under, release_up_to,
};
pub use setting::{commit_pending_route, set_all_auto_routes, set_route};

fn announced(message: String) -> CommandResult {
    CommandResult {
        announced: true,
        ..CommandResult::refused(message)
    }
}

pub const fn follows_preferred(kind: RouteKind) -> bool {
    match kind {
        RouteKind::Auto | RouteKind::Preferred => true,
        RouteKind::Unrestricted => false,
    }
}

pub fn is_junction(node: &GraphNode) -> bool {
    matches!(
        node.kind,
        TrackKind::Switch | TrackKind::Crossover | TrackKind::Flyover
    )
}

fn prefers(node: &GraphNode, entry: u8, exit: u8) -> bool {
    node.preferred
        .iter()
        .any(|p| p.entry == entry && p.exit == exit)
}

fn is_diverging(node: &GraphNode, lie: RailIndex) -> bool {
    let rail = usize::try_from(lie.0)
        .ok()
        .and_then(|at| node.rails.get(at));
    rail.is_some_and(|rail| rail.secondary)
}

pub fn beyond_route(graph: &RailGraph, state: &SimState, route: &Route) -> Option<Seg> {
    next_seg(graph, &state.lies, *route.segs.last()?)
}

/// why: RailOS counts the signal a route stops short of as its last cell.
pub fn ends_by_signal(graph: &RailGraph, state: &SimState, route: &Route) -> bool {
    beyond_route(graph, state, route).is_some_and(|next| is_facing_signal(graph, next))
}

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
