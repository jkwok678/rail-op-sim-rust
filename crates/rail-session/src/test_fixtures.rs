//! A train and a view with nothing happening, for tests to change.

use rail_sim::disruptions::DisruptionLevel;
use rail_sim::types::{Counters, RunState, ScoringBasis, TrainId, TrainStatus};
use rail_sim::view_types::{DisruptionsView, SignallerMode, SimView, TrainView, ViewSeg};

pub(crate) fn train_view() -> TrainView {
    TrainView {
        id: TrainId(1),
        headcode: "1A01".to_owned(),
        long_service_ref: None,
        description: String::new(),
        status: TrainStatus::Running,
        wait: None,
        speed_kmh: 0.0,
        segs: Vec::new(),
        next: String::new(),
        timetable_index: 0,
        arrived: false,
        working_done: false,
        signaller_control: false,
        signaller_mode: SignallerMode::Stop,
        can_restore_timetable: false,
        follow_on_service_ref: None,
        reminder: None,
        calling_on_allowed: false,
        random_delay_mins: None,
        failed: false,
        train_ahead: false,
    }
}

pub(crate) fn seg(gx: i32, gy: i32, from: f64, to: f64) -> ViewSeg {
    ViewSeg {
        gx,
        gy,
        entry: 3,
        exit: 5,
        from,
        to,
    }
}

pub(crate) fn sim_view() -> SimView {
    SimView {
        time: 6.0 * 3600.0,
        run: RunState::Prestart,
        speed: 1.0,
        message: None,
        signals: Vec::new(),
        points: Vec::new(),
        level_crossings: Vec::new(),
        routes: Vec::new(),
        locked_routes: Vec::new(),
        pending_route: None,
        trains: Vec::new(),
        arrivals: Vec::new(),
        upcoming: Vec::new(),
        actions_due: Vec::new(),
        counters: Counters::default(),
        scoring: ScoringBasis::default(),
        disruptions: DisruptionsView {
            delays: DisruptionLevel::None,
            train_failure_hours: 0.0,
            failures: DisruptionLevel::None,
        },
        failures: Vec::new(),
    }
}
