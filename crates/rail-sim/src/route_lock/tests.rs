use super::*;
use crate::context::testing::{empty_state, train};
use crate::fixtures::*;
use crate::graph::build_graph;
use crate::types::RouteKind;

/// Cells `from` to `to` of a line, run left to right.
fn cells(from: u32, to: u32) -> Vec<Seg> {
    let seg = |id| Seg {
        node: NodeId(id),
        entry: 3,
        exit: 5,
    };
    (from..=to).map(seg).collect()
}

fn route(id: &str, segs: Vec<Seg>) -> Route {
    Route {
        id: id.to_owned(),
        kind: RouteKind::Preferred,
        segs,
    }
}

/// Whether cancelling cells 5 to 10 needs a lock, with a route from 1 to 4
/// before it and a train whose front is in `front`.
fn needs_lock(tokens: &str, front: u32, speed: f64, clear: bool) -> bool {
    let graph = build_graph(&one_way_line(tokens));
    let mut state = empty_state(&graph);
    state.aspects.0.fill(i32::from(clear));
    state.routes = vec![route("R1", cells(1, 4)), route("R2", cells(5, 10))];
    state.trains.push(Train {
        segs: cells(front, front),
        speed,
        ..train(1)
    });
    let cancelled = &state.routes[1];
    lock_required(&graph, &state, cancelled, &cancelled.segs, 0)
}

const PLAIN: &str = "X----------X";

#[test]
fn a_moving_train_on_the_route_or_coming_towards_it_needs_a_lock() {
    assert!(needs_lock(PLAIN, 7, 10.0, true));
    assert!(needs_lock(PLAIN, 2, 10.0, true));
    // why: the last cell before any route counts too.
    assert!(needs_lock(PLAIN, 0, 10.0, true));
}

#[test]
fn a_stopped_train_a_red_signal_or_three_signals_need_none() {
    assert!(!needs_lock(PLAIN, 7, 0.0, true));
    assert!(!needs_lock(PLAIN, 2, 0.0, true));
    assert!(needs_lock("X--->------X", 2, 10.0, true));
    assert!(!needs_lock("X--->------X", 2, 10.0, false));
    assert!(needs_lock("X--->>-----X", 2, 10.0, true));
    assert!(!needs_lock("X-->>>-----X", 2, 10.0, true));
}

#[test]
fn a_lock_has_an_id_of_its_own_and_ends_after_two_minutes() {
    let graph = build_graph(&line(PLAIN));
    let mut state = empty_state(&graph);
    state.next_route_id = 7;
    let result = lock_route(&mut state, route("R2", cells(5, 10)));
    assert!(result.ok);
    let lock = state.locked_routes[0].clone();
    assert_eq!(lock.route.id, "R7");
    assert_eq!(lock.part_of.as_deref(), Some("R2"));

    let [held, free] = [cells(5, 5)[0], cells(4, 4)[0]];
    let holder = locked_holder(&graph, &state, held);
    assert_eq!(holder, Some(&lock.route));
    assert_eq!(held_message(&state, holder, "Taken."), LOCKED_MESSAGE);
    assert_eq!(held_message(&state, None, "Taken."), "Taken.");
    assert_eq!(locked_holder(&graph, &state, free), None);
    assert!(locked_at(&state, Some(held.node)));
    assert!(!locked_at(&state, Some(free.node)));
    assert!(!locked_at(&state, None));

    state.time += 119.9;
    release_locks(&mut state);
    assert!(is_locked(&state, &lock.route));
    state.time += 0.1;
    release_locks(&mut state);
    assert!(!is_locked(&state, &lock.route));
}
