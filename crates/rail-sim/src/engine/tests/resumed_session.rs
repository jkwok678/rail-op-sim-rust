use rail_core::map::RailMap;
use rail_core::timetable::{Service, Timetable};

use crate::engine::EngineOptions;
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{Session, cell, name_cells, one_way_line, service, session_with, timetable};
use crate::types::{
    BarrierState, CommandResult, RouteKind, RunStatus, SimCommand, TrainId, TrainStatus, WaitReason,
};

fn railway() -> (RailMap, Timetable) {
    let mut map = one_way_line("X->-P->-L->-X");
    name_cells(&mut map, &[4], 0, "Ashfield");
    let calling = |reference: &str, [enter, arrive, depart, exit]: [&str; 4]| -> Service {
        let actions = vec![
            start(enter, 0, 1),
            stop("Ashfield", arrive, depart),
            finish_exit(exit, 12),
        ];
        service(reference, actions)
    };
    let services = vec![
        calling("1A01", ["06:00", "06:01", "06:02", "06:04"]),
        calling("1A02", ["06:03", "06:05", "06:06", "06:08"]),
        calling("1A03", ["06:20", "06:22", "06:23", "06:25"]),
    ];
    (map, timetable(services))
}

fn auto_route(from: i32, to: i32) -> SimCommand {
    SimCommand::SetRoute {
        from: cell(from, 0),
        to: cell(to, 0),
        kind: RouteKind::Auto,
        via: Vec::new(),
    }
}

/// One train under signaller control at a red signal, one dwelling and one still
/// to come, with a set automatic route, a used preferred one, a route that is
/// still setting, and lowered barriers.
fn busy_session(map: &RailMap, timetable: Timetable) -> Session {
    let mut s = session_with(map, timetable);
    let done = CommandResult::done();
    assert_eq!(s.handle(auto_route(2, 6)), done);
    assert_eq!(s.handle(route_to(6, 10)), done);
    s.handle(SimCommand::Run);
    s.advance(230.0);
    let train_id = TrainId(1);
    assert!(s.handle(SimCommand::TakeControl { train_id }).ok);
    assert_eq!(s.handle(auto_route(10, 12)), done);

    let state = s.state();
    assert_eq!(state.trains[train_id].wait, Some(WaitReason::Signal));
    assert_eq!(state.trains[TrainId(2)].status, TrainStatus::Dwelling);
    let kinds: Vec<RouteKind> = state.routes.iter().map(|route| route.kind).collect();
    assert_eq!(kinds, [RouteKind::Auto]);
    assert!(state.pending.is_some());
    assert_eq!(state.crossings[0].barriers, BarrierState::Down);
    s
}

#[test]
fn opens_a_session_saved_in_the_middle_of_everything_and_plays_it_to_the_end() {
    let (map, timetable) = railway();
    let before = busy_session(&map, timetable.clone());
    let mut s = Session::new(EngineOptions {
        snapshot: Some(saved(&before)),
        ..EngineOptions::new(&map, timetable)
    });
    let trains = s.state().trains.iter();
    let headcodes: Vec<&str> = trains.map(|train| train.headcode.as_str()).collect();
    assert_eq!(headcodes, ["1A01", "1A02"]);

    s.handle(SimCommand::Run);
    s.advance(1.0);
    let train_id = TrainId(1);
    assert!(s.handle(SimCommand::RestoreTimetable { train_id }).ok);
    // why: a preferred route is used up by each train, so the next needs its own.
    for _ in 0..2 {
        s.advance(60.0);
        assert_eq!(s.handle(route_to(6, 10)), CommandResult::done());
        s.advance(900.0);
    }
    let runs = s.state().runs.iter();
    let statuses: Vec<RunStatus> = runs.map(|run| run.status).collect();
    assert_eq!(statuses, [RunStatus::Done; 3]);
    assert_eq!(s.state().counters.spads, 0.0);
}
