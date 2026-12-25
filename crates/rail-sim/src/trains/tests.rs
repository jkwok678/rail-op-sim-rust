use super::*;
use crate::context::testing::{empty_state, train};
use crate::crossings::initial_crossings;
use crate::fixtures::*;
use crate::graph::build_graph;
use rail_core::map::RailMap;

const DT: f64 = 0.1;

struct Bench {
    graph: RailGraph,
    state: SimState,
    events: Vec<MoveEvent>,
}

impl Bench {
    fn new(map: &RailMap) -> Self {
        let graph = build_graph(map);
        let mut state = empty_state(&graph);
        for node in &graph.nodes.0 {
            state.lies[node.id] = node.default_lie;
        }
        state.crossings = initial_crossings(&graph);
        Self {
            graph,
            state,
            events: Vec::new(),
        }
    }

    fn on(tokens: &str) -> Self {
        Self::new(&line(tokens))
    }

    fn add(&mut self, rear: Cell, front: Cell, spec: TrainSpec) -> TrainId {
        let position = start_position(&self.graph, &self.state.lies, rear, front).unwrap();
        let id = TrainId(self.state.next_train_id);
        self.state.next_train_id += 1;
        let working = train(0).working;
        self.state.trains.push(Train {
            segs: position.segs,
            front_m: position.front_m,
            ..train_from_spec(id, "1A01", "", &spec, working)
        });
        id
    }

    fn run(&mut self, id: TrainId, stop_at: Option<&str>, steps: usize) {
        for _ in 0..steps {
            if self.state.trains[id].segs.is_empty() {
                return;
            }
            let (graph, state) = (&self.graph, &mut self.state);
            move_train(graph, state, id, stop_at, DT, &mut self.events);
        }
    }

    fn drive(&mut self, id: TrainId, order: SignallerOrder) {
        self.state.trains[id].control = TrainControl::Signaller {
            order,
            restore_location: None,
            allowed_red_signal_node: None,
        };
    }

    fn front_cell(&self, id: TrainId) -> Cell {
        self.graph[front(&self.state.trains[id]).node].cell
    }
}

fn at_speed(start_speed_kmh: f64) -> TrainSpec {
    TrainSpec {
        start_speed_kmh,
        ..TRAIN
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-7
}

#[test]
fn waits_in_the_cell_before_a_red_signal() {
    let mut bench = Bench::on("X-->--X");
    let id = bench.add(cell(1, 0), cell(2, 0), TRAIN);
    bench.run(id, None, 300);
    let train = &bench.state.trains[id];
    assert_eq!((train.speed, train.wait), (0.0, Some(WaitReason::Signal)));
    assert_eq!(bench.front_cell(id), cell(2, 0));
}

#[test]
fn stops_short_of_a_red_signal_from_line_speed() {
    let mut bench = Bench::on(&format!("X-{}>-X", "-".repeat(30)));
    let id = bench.add(cell(1, 0), cell(2, 0), TRAIN);
    let mut top = 0.0;
    for _ in 0..6000 {
        bench.run(id, None, 1);
        top = f64::max(top, bench.state.trains[id].speed);
    }
    assert!(top * 3.6 > 100.0);
    assert_eq!(bench.front_cell(id), cell(31, 0));
    assert!((bench.state.trains[id].front_m - 100.0).abs() < 5e-4);
    let stopped = MoveEvent::Stopped {
        train: id,
        reason: Some(WaitReason::Signal),
    };
    assert_eq!(bench.events.last(), Some(&stopped));
}

#[test]
fn creeps_up_to_a_red_signal_without_passing_it_however_weak_its_brakes() {
    let mut bench = Bench::on(&format!("X-{}>-X", "-".repeat(6)));
    let freight = TrainSpec {
        mass_tonnes: 1500.0,
        brake_force_tonnes: 30.0,
        ..at_speed(30.0)
    };
    let id = bench.add(cell(1, 0), cell(2, 0), freight);
    bench.run(id, None, 6000);
    let train = &bench.state.trains[id];
    assert_eq!(train.status, TrainStatus::Waiting);
    assert_eq!(train.wait, Some(WaitReason::Signal));
    let spads = |e: &MoveEvent| matches!(e, MoveEvent::Spad { .. });
    assert!(!bench.events.iter().any(spads));
}

#[test]
fn stops_at_buffers_and_hits_them_when_too_fast() {
    let mut bench = Bench::on("X------]");
    let id = bench.add(cell(1, 0), cell(2, 0), TRAIN);
    bench.run(id, None, 3000);
    assert_eq!(bench.state.trains[id].wait, Some(WaitReason::Buffers));
    assert_eq!(bench.front_cell(id), cell(7, 0));

    let mut bench = Bench::on("X------]");
    let id = bench.add(cell(5, 0), cell(6, 0), at_speed(120.0));
    bench.run(id, None, 50);
    let hit = |e: &MoveEvent| matches!(e, MoveEvent::BufferCrash { .. });
    assert!(bench.events.iter().any(hit));
}

#[test]
fn comes_in_at_an_exit_and_leaves_whole_at_the_other() {
    let mut bench = Bench::on("X---------X");
    let id = bench.add(cell(0, 0), cell(1, 0), at_speed(60.0));
    assert_eq!(bench.state.trains[id].segs.len(), 1);
    bench.run(id, None, 3000);
    assert!(bench.state.trains[id].segs.is_empty());
    let last = Seg {
        node: node_at(&bench.graph, cell(10, 0)).unwrap(),
        entry: 3,
        exit: 5,
    };
    let left = MoveEvent::Left {
        train: id,
        seg: last,
    };
    assert_eq!(bench.events.last(), Some(&left));
}

#[test]
fn runs_past_a_signal_that_goes_red_too_close_to_stop() {
    let mut bench = Bench::on("X--->------X");
    let id = bench.add(cell(2, 0), cell(3, 0), at_speed(60.0));
    bench.run(id, None, 1);
    let signal = node_at(&bench.graph, cell(4, 0)).unwrap();
    let spad = |e: &MoveEvent| matches!(e, MoveEvent::Spad { seg, .. } if seg.node == signal);
    assert!(bench.events.iter().any(spad));
}

#[test]
fn one_allowed_past_a_red_uses_that_up_on_entering() {
    let mut bench = Bench::on("X--->------X");
    let id = bench.add(cell(2, 0), cell(3, 0), at_speed(60.0));
    bench.state.trains[id].control = TrainControl::Signaller {
        order: SignallerOrder::Move,
        restore_location: None,
        allowed_red_signal_node: node_at(&bench.graph, cell(4, 0)),
    };
    bench.run(id, None, 1);
    assert!(matches!(bench.events[..], [MoveEvent::Entered { .. }]));
    let used = TrainControl::Signaller {
        order: SignallerOrder::Move,
        restore_location: None,
        allowed_red_signal_node: None,
    };
    assert_eq!(bench.state.trains[id].control, used);
}

#[test]
fn a_train_ahead_is_run_into_but_stops_one_the_signaller_drives() {
    let set_up = || {
        let mut bench = Bench::on("X--------->-X");
        let ahead = bench.add(cell(8, 0), cell(9, 0), TRAIN);
        let behind = bench.add(cell(1, 0), cell(2, 0), TRAIN);
        (bench, ahead, behind)
    };
    let (mut bench, ahead, behind) = set_up();
    bench.run(behind, None, 2000);
    let crash = MoveEvent::Crash {
        train: behind,
        others: vec![ahead],
    };
    assert!(bench.events.contains(&crash));

    let (mut bench, _, behind) = set_up();
    bench.drive(behind, SignallerOrder::Move);
    bench.run(behind, None, 2000);
    assert_eq!(bench.state.trains[behind].wait, Some(WaitReason::Train));
    assert_eq!(bench.front_cell(behind), cell(7, 0));
}

#[test]
fn a_train_right_behind_another_waits_for_the_line_to_clear_to_the_next_signal() {
    let mut bench = Bench::on("X-------->----X");
    let ahead = bench.add(cell(4, 0), cell(5, 0), TRAIN);
    let behind = bench.add(cell(2, 0), cell(3, 0), TRAIN);
    bench.run(behind, None, 10);
    assert_eq!(bench.state.trains[behind].wait, Some(WaitReason::Train));
    bench.run(ahead, None, 600);
    assert_eq!(bench.front_cell(ahead), cell(8, 0));
    bench.run(behind, None, 10);
    assert_eq!(bench.state.trains[behind].speed, 0.0);
    let (graph, state) = (&bench.graph, &bench.state);
    assert!(held_behind_train(graph, state, &state.trains[behind]));

    bench.state.trains.remove(ahead);
    bench.run(behind, None, 10);
    assert!(bench.state.trains[behind].speed > 0.0);
}

#[test]
fn stops_at_the_far_end_of_the_place_it_is_due_at() {
    let mut map = line("X--PPP----X");
    name_cells(&mut map, &[3, 4, 5], 0, "Bay");
    let mut bench = Bench::new(&map);
    let id = bench.add(cell(1, 0), cell(2, 0), TRAIN);
    bench.run(id, Some("Bay"), 1000);
    assert_eq!(bench.state.trains[id].wait, Some(WaitReason::Station));
    assert_eq!(bench.front_cell(id), cell(5, 0));
}

#[test]
fn points_set_against_a_train_derail_it() {
    let mut bench = Bench::new(&passing_loop());
    let id = bench.add(cell(3, 1), cell(4, 1), TRAIN);
    bench.run(id, None, 600);
    let points = node_at(&bench.graph, cell(5, 0)).unwrap();
    let off = |e: &MoveEvent| matches!(e, MoveEvent::Derailed { seg, .. } if seg.node == points);
    assert!(bench.events.iter().any(off));
}

#[test]
fn a_step_moves_one_cell_and_ends_in_a_stop() {
    let mut bench = Bench::on("X--------X");
    let id = bench.add(cell(1, 0), cell(2, 0), TRAIN);
    bench.drive(id, SignallerOrder::Step { remaining_m: 100.0 });
    bench.run(id, None, 1000);
    let train = &bench.state.trains[id];
    assert_eq!(bench.front_cell(id), cell(3, 0));
    assert_eq!(order_of(train), Some(SignallerOrder::Stop));
    assert_eq!(train.wait, Some(WaitReason::Signaller));
}

const LONG: &str = "X----------------------------------------X";

#[test]
fn power_reaches_the_rail_at_80_percent_with_no_limit_for_grip() {
    let mut bench = Bench::on(LONG);
    let id = bench.add(cell(1, 0), cell(2, 0), at_speed(72.0));
    bench.run(id, None, 1);
    let v = bench.state.trains[id].speed;
    assert!(close((v * v - 400.0) / 2.0 / 0.1, 8.0));

    let mut bench = Bench::on(LONG);
    let id = bench.add(cell(1, 0), cell(2, 0), TRAIN);
    bench.run(id, None, 100);
    assert!(close(bench.state.trains[id].speed, 160.0_f64.sqrt()));
}

#[test]
fn a_train_without_power_coasts_to_a_stand() {
    let mut bench = Bench::on(LONG);
    let unpowered = TrainSpec {
        power_kw: 0.0,
        ..at_speed(72.0)
    };
    let id = bench.add(cell(1, 0), cell(2, 0), unpowered);
    bench.run(id, None, 1000);
    assert!(close(bench.state.trains[id].speed, 17.0));
    bench.state.trains[id].speed = 1.0;
    bench.run(id, None, 400);
    let train = &bench.state.trains[id];
    assert_eq!((train.speed, train.wait), (0.0, Some(WaitReason::Power)));
}

#[test]
fn being_called_on_and_the_signaller_cap_a_train() {
    let capped = Train {
        signaller_max_speed: Some(10.0),
        ..train(1)
    };
    assert_eq!(effective_max_speed(&capped), 30.0);
    let driven = Train {
        control: TrainControl::Signaller {
            order: SignallerOrder::Move,
            restore_location: None,
            allowed_red_signal_node: None,
        },
        ..capped
    };
    assert_eq!(effective_max_speed(&driven), 10.0);
    let called_on = Train {
        calling_on: true,
        ..driven
    };
    assert_eq!(effective_max_speed(&called_on), CALL_ON_MAX_SPEED_MS);
}

#[test]
fn a_train_on_a_crossing_diagonal_is_in_the_way() {
    let mut bench = Bench::new(&crossed_diagonals(false));
    let (graph, lies) = (&bench.graph, &bench.state.lies);
    let every: Vec<Seg> = graph
        .nodes
        .0
        .iter()
        .flat_map(|n| n.paths.iter().map(|p| (n.id, p)))
        .map(|(node, p)| Seg {
            node,
            entry: p.entry,
            exit: p.exit,
        })
        .collect();
    assert!(!every.is_empty() && !lies.0.is_empty());
    for &held in &every {
        let standing = Train {
            segs: vec![held],
            ..train(1)
        };
        let keys = train_keys(graph, [&standing]);
        for &seg in &every {
            let expected = crate::occupancy::holder_of(graph, &keys, seg).is_some();
            assert_eq!(segs_occupied(graph, [&standing], &[seg], None), expected);
            assert!(!segs_occupied(
                graph,
                [&standing],
                &[seg],
                Some(standing.id)
            ));
        }
    }
    let id = bench.add(cell(0, 0), cell(1, 0), TRAIN);
    assert_eq!(bench.front_cell(id), cell(0, 0));
}

#[test]
fn spans_lay_a_train_back_two_cells_from_its_front() {
    let mut bench = Bench::on("X----X");
    let id = bench.add(cell(1, 0), cell(2, 0), TRAIN);
    let spans = |bench: &Bench| -> Vec<(f64, f64)> {
        let spans = train_spans(&bench.graph, &bench.state.trains[id]);
        spans.iter().map(|s| (s.from, s.to)).collect()
    };
    assert_eq!(spans(&bench), [(0.0, 1.0), (0.0, 1.0)]);

    let train = &mut bench.state.trains[id];
    let next = Seg {
        node: NodeId(3),
        ..front(train)
    };
    train.segs.push(next);
    train.front_m = 25.0;
    assert_eq!(spans(&bench), [(0.25, 1.0), (0.0, 1.0), (0.0, 0.25)]);
}
