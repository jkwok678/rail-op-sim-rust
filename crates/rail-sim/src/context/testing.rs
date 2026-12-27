//! A session to try single rules on, on a railway of one row of track.

use indexmap::IndexMap;
use rail_core::enums::{BufferType, DirectedType, ExitType, SignalType, StraightType, SwitchType};
use rail_core::timetable::{Cell, SimTime, Timetable};
use rail_core::track::{Subtype, TrackKind};

use super::RunnerContext;
use crate::chances::{Chances, RAILOS_CHANCES};
use crate::disruptions::DisruptionLevel;
use crate::graph::{GraphNode, NodeId, PerNode, RailGraph, RailIndex};
use crate::log::PerformanceLog;
use crate::random::{random_below, seed_random};
use crate::service_index::{ServiceIndex, index_services};
use crate::signalling::AspectInputs;
use crate::speed_restrictions::plain_track_of;
use crate::timetable::run_due;
use crate::types::{
    Counters, RandomState, RunState, SimState, Train, TrainControl, TrainId, TrainStatus,
    TrainWorking, Trains,
};

pub const SIX: f64 = 21_600.0;

fn node(id: u32, subtype: Subtype) -> GraphNode {
    GraphNode {
        id: NodeId(id),
        cell: Cell {
            gx: i32::try_from(id).unwrap(),
            gy: 0,
        },
        kind: subtype.kind(),
        subtype,
        rails: Vec::new(),
        paths: Vec::new(),
        default_lie: RailIndex(0),
        signal_exit: None,
        signal_aspects: if subtype.kind() == TrackKind::Signal {
            4
        } else {
            0
        },
        dead_end: None,
        location: None,
        preferred: Vec::new(),
        occ_keys: [id * 2, id * 2 + 1],
        crossing: None,
    }
}

/// `X` exit, `-` straight, `>` directed, `S` signal, `Y` points and `]` buffers.
pub fn row(track: &str) -> RailGraph {
    let nodes: Vec<GraphNode> = (0..)
        .zip(track.chars())
        .map(|(id, c)| {
            let subtype = match c {
                'X' => Subtype::Exit(ExitType::ALL[0]),
                '-' => Subtype::Straight(StraightType::ALL[0]),
                '>' => Subtype::Directed(DirectedType::ALL[0]),
                'S' => Subtype::Signal(SignalType::ALL[0]),
                'Y' => Subtype::Switch(SwitchType::ALL[0]),
                ']' => Subtype::Buffer(BufferType::ALL[0]),
                _ => panic!("no track for {c}"),
            };
            node(id, subtype)
        })
        .collect();
    RailGraph {
        by_cell: nodes.iter().map(|n| (n.cell, n.id)).collect(),
        next: vec![None; nodes.len() * crate::graph::LINKS_PER_NODE],
        diagonals: vec![None; nodes.len() * crate::graph::LINKS_PER_NODE],
        nodes: PerNode(nodes),
        locations: IndexMap::new(),
        crossings: Vec::new(),
    }
}

pub fn empty_state(graph: &RailGraph) -> SimState {
    let nodes = graph.nodes.0.len();
    SimState {
        time: SIX,
        carry: 0.0,
        run: RunState::Prestart,
        speed: 1.0,
        lies: PerNode(vec![RailIndex(0); nodes]),
        aspects: PerNode(vec![0; nodes]),
        calling_on_signals: Vec::new(),
        crossings: Vec::new(),
        routes: Vec::new(),
        pending: None,
        locked_routes: Vec::new(),
        departures: Vec::new(),
        next_route_id: 1,
        trains: Trains::default(),
        next_train_id: 1,
        runs: Vec::new(),
        taken_over: Some(Vec::new()),
        counters: Counters::default(),
        random: seed_random(0),
        messages: Vec::new(),
        next_message_id: 1,
        delay_mode: DisruptionLevel::None,
        last_delay_at: None,
        train_failure_hours: 0.0,
        failure_mode: DisruptionLevel::None,
        failures: Vec::new(),
        track_checked_at: SIX,
    }
}

pub fn train(id: i64) -> Train {
    Train {
        id: TrainId(id),
        headcode: "1A01".to_owned(),
        description: String::new(),
        mass_kg: 100_000.0,
        power_w: 1_000_000.0,
        failed: false,
        join_refused: false,
        brake_rate: 1.0,
        max_speed: 30.0,
        signaller_max_speed: None,
        length_m: 200.0,
        segs: Vec::new(),
        front_m: 0.0,
        speed: 0.0,
        status: TrainStatus::Dwelling,
        wait: None,
        control: TrainControl::Timetable,
        reminder: None,
        action_reminders: Vec::new(),
        calling_on_allowed: false,
        calling_on: false,
        allowed_call_on_node: None,
        delay_s: 0.0,
        working: TrainWorking {
            service: "1A01".to_owned(),
            repeat: 0,
            index: 0,
            at: None,
            arrived_at: None,
            last_action_at: SIX,
            release_at: None,
            extra_dwell: 0.0,
            held_reported: false,
            done: false,
        },
    }
}

/// A random state whose next draws are the `(value, below)` given.
pub fn state_drawing(draws: &[(f64, f64)]) -> RandomState {
    let Some(&(value, below)) = draws.first() else {
        return seed_random(0);
    };
    let high = ((value + 0.5) / below * 134_217_728.0) as u32;
    let word = high << 5;
    (0..1_000_000_u32)
        .map(|i| [word.wrapping_sub(2), 1, i.wrapping_mul(0x9e37_79b1), 1])
        .find(|state| {
            let mut state = *state;
            draws
                .iter()
                .all(|&(value, below)| random_below(&mut state, below) == value)
        })
        .expect("no state gives those draws")
}

pub struct Bench {
    pub graph: RailGraph,
    pub state: SimState,
    pub services: ServiceIndex,
    pub log: PerformanceLog,
    pub chances: Chances,
    pub plain_track: Vec<NodeId>,
    pub aspect_inputs: Option<AspectInputs>,
    pub run_due: Vec<SimTime>,
}

impl Bench {
    pub fn new(track: &str) -> Self {
        let graph = row(track);
        Self {
            state: empty_state(&graph),
            services: index_services(&Timetable {
                version: 1,
                title: None,
                start_time: SIX,
                services: Vec::new(),
                comments: Vec::new(),
            }),
            log: PerformanceLog::new(),
            chances: RAILOS_CHANCES,
            plain_track: plain_track_of(&graph),
            aspect_inputs: None,
            run_due: Vec::new(),
            graph,
        }
    }

    pub fn ctx(&mut self) -> RunnerContext<'_> {
        self.run_due = run_due(&self.state.runs, &self.services);
        RunnerContext {
            graph: &self.graph,
            state: &mut self.state,
            services: &self.services,
            log: &mut self.log,
            chances: &self.chances,
            plain_track: &self.plain_track,
            aspect_inputs: &mut self.aspect_inputs,
            run_due: &self.run_due,
        }
    }

    pub fn log_texts(&self) -> Vec<&str> {
        self.log.lines.iter().map(|l| l.text.as_str()).collect()
    }

    pub fn message_texts(&self) -> Vec<&str> {
        self.state
            .messages
            .iter()
            .map(|m| m.text.as_str())
            .collect()
    }
}
