use super::*;
use crate::context::testing::{empty_state, train};
use crate::crossings::initial_crossings;
use crate::fixtures::*;
use crate::graph::build_graph;
use crate::service_index::index_services;
use crate::types::{BarrierState, TrainWorking};
use rail_core::timetable::{ChangeDirection, FinishRemainHere, Stop};

const WAITING: TrainId = TrainId(2);

struct Bench {
    graph: RailGraph,
    state: SimState,
    services: ServiceIndex,
}

fn right(node: u32) -> Seg {
    Seg {
        node: NodeId(node),
        entry: 3,
        exit: 5,
    }
}

fn left(node: u32) -> Seg {
    Seg {
        node: NodeId(node),
        entry: 5,
        exit: 3,
    }
}

fn working(service: &str) -> TrainWorking {
    TrainWorking {
        service: service.to_owned(),
        ..train(0).working
    }
}

fn stop() -> Action {
    Action::Stop(Stop {
        location: "Bay".to_owned(),
        warning: None,
        arrive: Some(t("06:05")),
        depart: None,
        min_dwell_seconds: None,
    })
}

/// 2B02 waits at the red signal in cell 2, and `standing` is in Bay.
fn bench(tokens: &str, bay: &[i32], standing: Option<Vec<Seg>>) -> Bench {
    let mut map = line(tokens);
    name_cells(&mut map, bay, 0, "Bay");
    let graph = build_graph(&map);
    let mut state = empty_state(&graph);
    state.run = RunState::Running;
    state.crossings = initial_crossings(&graph);
    if let Some(segs) = standing {
        state.trains.push(Train {
            segs,
            working: working("1A01"),
            ..train(1)
        });
    }
    state.trains.push(Train {
        segs: vec![right(0), right(1)],
        front_m: 100.0,
        status: TrainStatus::Waiting,
        wait: Some(WaitReason::Signal),
        working: working("2B02"),
        ..train(WAITING.0)
    });
    let services = index_services(&timetable(vec![
        service("1A01", vec![stop()]),
        service("2B02", vec![stop()]),
    ]));
    Bench {
        graph,
        state,
        services,
    }
}

const APPROACH: &str = "-->-PPPP]";
const BAY: [i32; 4] = [4, 5, 6, 7];

impl Bench {
    fn allowed(&mut self) -> bool {
        refresh_calling_on_flags(&self.graph, &mut self.state, &self.services);
        self.state.trains[WAITING].calling_on_allowed
    }

    fn call(&mut self) -> CommandResult {
        call_on(&self.graph, &mut self.state, &self.services, cell(2, 0))
    }
}

#[test]
fn a_train_may_be_called_on_to_an_occupied_platform() {
    let mut bench = bench(APPROACH, &BAY, Some(vec![right(6), right(7)]));
    assert!(bench.allowed());
    assert_eq!(bench.call(), CommandResult::done());
    assert_eq!(bench.state.calling_on_signals, [NodeId(2)]);
    let [route] = &bench.state.routes[..] else {
        unreachable!("one route");
    };
    assert_eq!(
        (route.id.as_str(), route.kind),
        ("R1", RouteKind::Unrestricted)
    );
    assert_eq!(route.segs, [right(2), right(3), right(4)]);
    let called = &bench.state.trains[WAITING];
    assert!(called.calling_on && !called.calling_on_allowed);
    assert_eq!(called.allowed_call_on_node, Some(NodeId(2)));
    assert!(!bench.call().ok);

    end_calling_on(&mut bench.state, WAITING);
    assert!(bench.state.calling_on_signals.is_empty());
    assert_eq!(bench.state.trains[WAITING].allowed_call_on_node, None);
}

#[test]
fn an_empty_platform_does_not_allow_it() {
    let mut bench = bench(APPROACH, &BAY, None);
    assert!(!bench.allowed());
    let message = "No train can be called on at that signal.";
    assert_eq!(bench.call(), CommandResult::refused(message));
}

#[test]
fn a_facing_train_must_be_held_there() {
    let mut bench = bench(APPROACH, &BAY, Some(vec![left(7), left(6)]));
    assert!(!bench.allowed());
    for (action, allowed) in [
        (
            Action::FinishRemainHere(FinishRemainHere { warning: None }),
            true,
        ),
        (stop(), false),
    ] {
        bench.services = index_services(&timetable(vec![
            service("1A01", vec![action]),
            service("2B02", vec![stop()]),
        ]));
        assert_eq!(bench.allowed(), allowed);
    }
}

#[test]
fn a_stop_after_a_reversal_is_not_ahead() {
    let mut bench = bench(APPROACH, &BAY, Some(vec![right(6), right(7)]));
    let reverse = Action::ChangeDirection(ChangeDirection {
        warning: None,
        time: t("06:02"),
    });
    bench.services = index_services(&timetable(vec![service("2B02", vec![reverse, stop()])]));
    assert!(!bench.allowed());
}

#[test]
fn another_signal_in_between_does_not_allow_it() {
    let standing = Some(vec![right(7), right(8)]);
    assert!(!bench("-->>-PPPP]", &[5, 6, 7, 8], standing).allowed());
}

#[test]
fn free_track_is_locked_around_a_route_already_there() {
    let mut bench = bench(APPROACH, &BAY, Some(vec![right(6), right(7)]));
    bench.state.routes.push(Route {
        id: "R1".to_owned(),
        kind: RouteKind::Unrestricted,
        segs: vec![right(3)],
    });
    bench.state.next_route_id = 2;
    assert!(bench.call().ok);
    let routes = bench.state.routes.iter();
    let routes: Vec<_> = routes.map(|r| (r.id.as_str(), &r.segs[..])).collect();
    let expected = [
        ("R1", &[right(3)][..]),
        ("R2", &[right(2)]),
        ("R3", &[right(4)]),
    ];
    assert_eq!(routes, expected);
}

#[test]
fn it_is_refused_while_paused_or_where_there_is_no_signal() {
    let mut bench = bench(APPROACH, &BAY, Some(vec![right(6), right(7)]));
    let elsewhere = call_on(&bench.graph, &mut bench.state, &bench.services, cell(3, 0));
    let message = "There is no signal there.";
    assert_eq!(elsewhere, CommandResult::refused(message));
    bench.state.run = RunState::Paused;
    let message = "Cannot call on while paused.";
    assert_eq!(bench.call(), CommandResult::refused(message));
}

#[test]
fn the_signal_holds_a_called_on_train_until_the_barriers_are_down() {
    let mut bench = bench("-->LPPPP]", &BAY, Some(vec![right(6), right(7)]));
    assert!(bench.call().ok);
    assert_eq!(bench.state.crossings[0].barriers, BarrierState::Lowering);
    let cleared = |b: &Bench| cleared_call_on_node(&b.graph, &b.state, &b.state.trains[WAITING]);
    assert_eq!(cleared(&bench), None);
    bench.state.crossings[0].barriers = BarrierState::Down;
    assert_eq!(cleared(&bench), Some(NodeId(2)));
}
