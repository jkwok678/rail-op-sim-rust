use super::*;
use crate::context::testing::{empty_state, train};
use crate::fixtures::*;
use crate::graph::{build_graph, node_at};
use crate::types::RouteKind;

fn seg(graph: &RailGraph, (gx, gy): (i32, i32), entry: u8, exit: u8) -> Seg {
    let node = node_at(graph, cell(gx, gy)).unwrap();
    Seg { node, entry, exit }
}

fn train_on(id: i64, segs: Vec<Seg>) -> Train {
    Train { segs, ..train(id) }
}

#[test]
fn a_train_holds_its_cells_and_the_last_to_hold_one_is_named() {
    let graph = build_graph(&line("X---X"));
    let at = |gx| seg(&graph, (gx, 0), 3, 5);
    let trains = [
        train_on(1, vec![at(0), at(1)]),
        train_on(2, vec![at(1), at(2)]),
    ];
    let held = train_keys(&graph, &trains);
    let holders = [0, 1, 2, 3].map(|gx| holder_of(&graph, &held, at(gx)));
    let [one, two] = [1, 2].map(|id| Some(TrainId(id)));
    assert_eq!(holders, [one, two, two, None]);
}

#[test]
fn a_flyover_is_held_one_level_at_a_time_and_a_crossover_whole() {
    let held_across = |flyover| {
        let graph = build_graph(&crossing_lines(flyover));
        let held = held_by(&graph, &[seg(&graph, (4, 2), 3, 5)]);
        holder_of(&graph, &held, seg(&graph, (4, 2), 7, 1)).is_some()
    };
    assert!(!held_across(true));
    assert!(held_across(false));
}

#[test]
fn a_held_diagonal_fouls_the_one_across_it_and_not_itself() {
    let graph = build_graph(&crossed_diagonals(false));
    let held = held_by(&graph, &[seg(&graph, (3, 0), 3, 2)]);
    let across = seg(&graph, (4, 0), 5, 0);
    assert!(fouled_key(&graph, &held, across).is_some());
    assert_eq!(
        holder_of(&graph, &held, across),
        Some(seg(&graph, (3, 0), 3, 2))
    );
    let same = seg(&graph, (4, 1), 6, 5);
    assert_eq!(fouled_key(&graph, &held, same), None);
    assert_eq!(holder_of(&graph, &held, same), None);
}

#[test]
fn a_route_being_set_holds_its_rails() {
    let graph = build_graph(&line("X---X"));
    let at = |gx| seg(&graph, (gx, 0), 3, 5);
    let route = |id: &str, gx| Route {
        id: id.to_owned(),
        kind: RouteKind::Preferred,
        segs: vec![at(gx)],
    };
    let mut state = empty_state(&graph);
    state.routes.push(route("R1", 1));
    state.pending = Some(crate::types::PendingRoute {
        route: route("R2", 2),
        commit_at: 0.0,
        lies: Vec::new(),
    });
    let held = route_keys(&graph, &state);
    let holders = [1, 2, 3].map(|gx| holder_of(&graph, &held, at(gx)).map(|r| r.id.as_str()));
    assert_eq!(holders, [Some("R1"), Some("R2"), None]);
}

#[test]
fn facing_points_follow_the_lie_and_trailing_ones_the_only_way_out() {
    let graph = build_graph(&passing_loop());
    let mut state = empty_state(&graph);
    let switch = node_at(&graph, cell(2, 0)).unwrap();
    let ahead = |state: &_, from| {
        let SimState { lies, .. } = state;
        next_seg(&graph, lies, from).map(|seg| (seg.entry, seg.exit))
    };
    let approach = seg(&graph, (1, 0), 3, 5);
    let through = seg(&graph, (3, 0), 5, 3);
    let lie = |exit| path_of(&graph, seg(&graph, (2, 0), 3, exit)).unwrap().rail;

    state.lies[switch] = lie(5);
    assert_eq!(ahead(&state, approach), Some((3, 5)));
    assert!(!lies_against(
        &graph,
        &state.lies,
        seg(&graph, (2, 0), 5, 3)
    ));
    state.lies[switch] = lie(2);
    assert_eq!(ahead(&state, approach), Some((3, 2)));
    assert_eq!(ahead(&state, through), Some((5, 3)));
    assert!(lies_against(&graph, &state.lies, seg(&graph, (2, 0), 5, 3)));
}
