use rail_core::map::RailMap;
use rail_core::timetable::{
    Action, ChangeDescription, ChangeDirection, Service, StartNew, TrainSpec,
};

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{Session, TRAIN, cell, line, service, session, session_with, t, timetable};
use crate::graph::{LINKS_PER_NODE, NodeId, Step};
use crate::types::{RouteKind, SimCommand, TrainId, TrainStatus, WaitReason};
use crate::view_types::{ActionDueView, ActionPlace, Due};

/// why: every cell is 100 m, so a train that can only do this takes 12 s over each.
const SLOW_KMH: f64 = 30.0;

const SLOW: TrainSpec = TrainSpec {
    start_speed_kmh: SLOW_KMH,
    max_speed_kmh: SLOW_KMH,
    ..TRAIN
};

fn plain(cells: usize) -> String {
    "-".repeat(cells)
}

/// The list as `1A01 3`, or `1A01 now`.
fn listed(s: &Session) -> Vec<String> {
    let text = |action: &ActionDueView| match action.due {
        Due::Now => format!("{} now", action.headcode),
        Due::Minutes(minutes) => format!("{} {minutes}", action.headcode),
    };
    s.view().actions_due.iter().map(text).collect()
}

const NOTHING: [&str; 0] = [];

/// Limits the speed over every node from `first` on.
fn limit_from(s: &mut Session, first: usize, speed_kmh: f64) {
    for node in &mut s.graph.nodes.0[first..] {
        for path in &mut node.paths {
            path.speed_kmh = speed_kmh;
        }
    }
}

fn set_max_speed(s: &mut Session, id: TrainId, kmh: f64) {
    s.train_mut(id).max_speed = kmh / 3.6;
}

/// A train standing with its front at the end of cell 2, and the signal `cells` beyond it.
fn train_before(cells: usize) -> (Session, TrainId) {
    train_before_with(cells, "-X")
}

fn train_before_with(cells: usize, beyond: &str) -> (Session, TrainId) {
    let mut s = session(&line(&format!("X--{}>{beyond}", plain(cells))));
    let id = s.add_train(cell(1, 0), cell(2, 0));
    set_max_speed(&mut s, id, SLOW_KMH);
    (s, id)
}

fn add_other(s: &mut Session, rear: i32, front: i32) -> TrainId {
    let id = s.add_train(cell(rear, 0), cell(front, 0));
    s.train_mut(id).headcode = "2B02".to_owned();
    id
}

#[test]
fn an_action_is_due_at_the_next_red_signal_at_the_speed_railos_expects() {
    let (mut s, train_id) = train_before(100);
    set_max_speed(&mut s, train_id, 400.0);
    limit_from(&mut s, 0, 400.0);
    // why: 10 km, so 60 + 44√10 = 199 km/h.
    let expected = ActionDueView {
        headcode: "1A01".to_owned(),
        due: Due::Minutes(3.0),
        place: ActionPlace::Train { train_id },
        delayed: false,
    };
    assert_eq!(s.view().actions_due, [expected]);
}

#[test]
fn a_train_is_marked_once_it_has_a_whole_minute_of_random_delay() {
    let (mut s, id) = train_before(100);
    s.train_mut(id).delay_s = 59.0;
    let sent = s.drain_changes().actions_due.unwrap();
    let written = serde_json::to_value(&sent[0]).unwrap();
    assert_eq!(written.get("delayed"), None);
    s.train_mut(id).delay_s = 60.0;
    assert!(s.drain_changes().actions_due.unwrap()[0].delayed);
}

#[test]
fn a_train_is_held_down_by_what_limits_it_most() {
    for (limited_by, max, limits, due) in [
        ("the train", 60.0, 400.0, "1A01 10"),
        ("the track", 400.0, 60.0, "1A01 10"),
        ("RailOS's least", 400.0, 10.0, "1A01 20"),
        ("a train slower than that", 20.0, 10.0, "1A01 30"),
    ] {
        let (mut s, id) = train_before(100);
        set_max_speed(&mut s, id, max);
        limit_from(&mut s, 0, limits);
        assert_eq!(listed(&s), [due], "{limited_by}");
    }
}

#[test]
fn the_mean_of_the_limits_ahead_is_taken() {
    let (mut s, id) = train_before(100);
    set_max_speed(&mut s, id, 400.0);
    limit_from(&mut s, 0, 90.0);
    limit_from(&mut s, 53, 30.0);
    assert_eq!(listed(&s), ["1A01 9"]);
}

#[test]
fn the_present_speed_does_not_matter() {
    for speed in [0.0, 5.0, 30.0] {
        let (mut s, id) = train_before(50);
        set_max_speed(&mut s, id, 120.0);
        s.train_mut(id).speed = speed;
        // why: from a stand it really takes three minutes, not the ten it would at a crawl.
        assert_eq!(listed(&s), ["1A01 2"], "at {speed} m/s");
    }
}

#[test]
fn whole_minutes_are_shown_and_an_hour_or_more_is_left_out() {
    for (cells, due) in [(1, "now"), (2, "0"), (4, "0"), (5, "1"), (299, "59")] {
        let (s, _) = train_before(cells);
        assert_eq!(listed(&s), [format!("1A01 {due}")], "{cells} cells");
    }
    assert_eq!(listed(&train_before(300).0), NOTHING);
}

#[test]
fn signals_that_are_clear_are_looked_past() {
    let (mut s, _) = train_before_with(5, "--------->-X");
    assert_eq!(listed(&s), ["1A01 1"]);
    s.handle(SimCommand::Run);
    try_route(&mut s, 8, 18, RouteKind::Preferred);
    s.advance(1.0);
    assert_eq!(listed(&s), ["1A01 2"]);
}

#[test]
fn a_train_standing_at_the_signal_is_due_now() {
    let (mut s, id) = train_before(1);
    s.handle(SimCommand::Run);
    s.advance(60.0);
    assert_eq!(s.train(id).wait, Some(WaitReason::Signal));
    assert_eq!(listed(&s), ["1A01 now"]);
}

#[test]
fn a_wrecked_or_stopped_train_is_due_now() {
    let waiting = TrainStatus::Waiting;
    for (status, wait) in [
        (TrainStatus::Crashed, None),
        (TrainStatus::Derailed, None),
        (TrainStatus::Spad, None),
        (waiting, Some(WaitReason::Train)),
        (waiting, Some(WaitReason::Buffers)),
    ] {
        let (mut s, id) = train_before(30);
        s.train_mut(id).status = status;
        s.train_mut(id).wait = wait;
        assert_eq!(listed(&s), ["1A01 now"], "{status:?} {wait:?}");
    }
}

#[test]
fn a_train_the_signaller_stopped_is_left_out_until_told_to_move() {
    let (mut s, train_id) = train_before(10);
    s.handle(SimCommand::TakeControl { train_id });
    assert_eq!(listed(&s), NOTHING);
    s.handle(SimCommand::MoveForwards { train_id });
    assert_eq!(listed(&s), ["1A01 2"]);
}

#[test]
fn a_red_signal_the_signaller_let_it_pass_is_looked_past() {
    let (mut s, train_id) = train_before_with(0, "--------->-X");
    s.handle(SimCommand::TakeControl { train_id });
    s.handle(SimCommand::PassRed { train_id });
    assert_eq!(listed(&s), ["1A01 2"]);
}

#[test]
fn a_train_being_called_on_is_left_out() {
    let (mut s, id) = train_before(0);
    s.train_mut(id).allowed_call_on_node = Some(NodeId(3));
    assert_eq!(listed(&s), NOTHING);
    s.train_mut(id).allowed_call_on_node = None;
    s.train_mut(id).calling_on = true;
    assert_eq!(listed(&s), NOTHING);
}

#[test]
fn a_train_that_has_finished_or_has_no_power_is_left_out() {
    let (mut s, id) = train_before(5);
    s.train_mut(id).working.done = true;
    assert_eq!(listed(&s), NOTHING);
    let (mut s, id) = train_before(5);
    s.train_mut(id).power_w = 0.0;
    assert_eq!(listed(&s), NOTHING);
}

#[test]
fn a_train_that_meets_no_red_signal_is_left_out() {
    for tokens in ["X-----]", "X-----X"] {
        let mut s = session(&line(tokens));
        s.add_train(cell(1, 0), cell(2, 0));
        assert_eq!(listed(&s), NOTHING, "{tokens}");
    }
    let mut s = session(&line("X-----X"));
    s.add_train(cell(1, 0), cell(2, 0));
    // why: joins the right end of cell 5 to the left end of cell 1, to make a loop.
    s.graph.next[5 * LINKS_PER_NODE + 5] = Some(Step {
        node: NodeId(1),
        entry: 3,
    });
    assert_eq!(listed(&s), NOTHING);
}

#[test]
fn a_train_that_comes_up_behind_another_first_is_left_out() {
    let (mut s, _) = train_before(10);
    let ahead = add_other(&mut s, 6, 7);
    set_max_speed(&mut s, ahead, SLOW_KMH);
    assert_eq!(listed(&s), ["2B02 1"]);
}

#[test]
fn a_red_signal_in_an_automatic_route_needs_nothing() {
    let (mut s, id) = train_before_with(5, "-----X");
    s.handle(SimCommand::Run);
    try_route(&mut s, 8, 14, RouteKind::Auto);
    s.advance(5.0);
    let ahead = add_other(&mut s, 10, 11);
    s.train_mut(ahead).status = TrainStatus::Crashed;
    s.train_mut(ahead).speed = 0.0;
    s.advance(1.0);
    let aspects: Vec<i32> = s.view().signals.iter().map(|s| s.aspect).collect();
    assert_eq!(aspects, [0]);
    assert_eq!(s.train(id).status, TrainStatus::Running);
    assert_eq!(listed(&s), ["2B02 now"]);
}

/// Barton at `gx`, with `after` beyond it.
fn platform_at(gx: usize, after: &str) -> RailMap {
    let at = i32::try_from(gx).unwrap();
    let tokens = format!("X{}P{after}", plain(gx - 1));
    named_line(&tokens, &[(&[at], "Barton")])
}

fn stopping(actions: Vec<Action>) -> Service {
    Service {
        train: Some(SLOW),
        ..service("1A01", [vec![start("06:00", 0, 1)], actions].concat())
    }
}

/// 1A01 standing at Barton, 70 s after it came in.
fn dwelling(actions: Vec<Action>, after: &str) -> (Session, TrainId) {
    let mut s = running_with(&platform_at(4, after), vec![stopping(actions)]);
    s.advance(70.0);
    let id = s.headed("1A01");
    assert_eq!(s.train(id).status, TrainStatus::Dwelling);
    (s, id)
}

/// 1A01 still on its way to Barton at 20.
fn approaching(actions: Vec<Action>) -> (Session, TrainId) {
    let mut s = running_with(&platform_at(20, "->-X"), vec![stopping(actions)]);
    s.advance(5.0);
    let id = s.headed("1A01");
    assert_eq!(s.train(id).status, TrainStatus::Running);
    (s, id)
}

fn call() -> Action {
    stop("Barton", "06:01", "06:10")
}

#[test]
fn the_time_until_it_leaves_is_added_to_the_run() {
    let (s, _) = dwelling(vec![call(), finish_exit("07:00", 7)], "---------->-X");
    // why: 8 min 50 s until 06:10, then ten cells of 12 s.
    assert_eq!(listed(&s), ["1A01 10"]);
}

#[test]
fn a_train_with_something_else_to_do_first_is_left_out() {
    let reverse = Action::ChangeDirection(ChangeDirection {
        warning: None,
        time: t("06:05"),
    });
    let actions = vec![arrive("Barton", "06:01"), reverse, finish_exit("07:00", 0)];
    assert_eq!(listed(&dwelling(actions, "->-X").0), NOTHING);
}

#[test]
fn a_new_description_is_looked_past() {
    let rename = Action::ChangeDescription(ChangeDescription {
        warning: None,
        time: t("06:05"),
        description: "Extra".to_owned(),
    });
    let actions = vec![
        arrive("Barton", "06:01"),
        rename,
        depart("Barton", "06:10"),
        finish_exit("07:00", 7),
    ];
    assert_eq!(listed(&dwelling(actions, "->-X").0), ["1A01 9"]);
}

#[test]
fn a_train_held_by_one_right_in_front_is_left_out() {
    let (mut s, id) = dwelling(vec![call(), finish_exit("07:00", 7)], "----->-X");
    assert_eq!(listed(&s), ["1A01 9"]);
    let ahead = s.add_train(cell(5, 0), cell(6, 0));
    s.train_mut(ahead).status = TrainStatus::Crashed;
    s.advance(1.0);
    assert_eq!(s.train(id).wait, Some(WaitReason::Train));
    assert_eq!(listed(&s), ["1A01 now"]);
    let place = s.view().actions_due[0].place;
    assert_eq!(place, ActionPlace::Train { train_id: ahead });
}

#[test]
fn a_stop_yet_to_be_made_counts_unless_the_signaller_drives() {
    let (mut s, train_id) = approaching(vec![call(), finish_exit("07:00", 23)]);
    assert_eq!(listed(&s), ["1A01 10"]);
    s.handle(SimCommand::TakeControl { train_id });
    // why: about 21 cells of 12 s, and none of the wait until 06:10.
    assert_eq!(listed(&s), ["1A01 4"]);
}

#[test]
fn a_train_that_ends_its_journey_before_the_signal_is_left_out() {
    let (s, _) = approaching(vec![arrive("Barton", "06:01"), remain_here()]);
    assert_eq!(listed(&s), NOTHING);
}

/// `services` still to come in at 0, with the first signal at 10.
fn entering(service: Service) -> Session {
    let map = line(&format!("X{}>-X", plain(9)));
    session_with(&map, timetable(vec![service]))
}

fn slow_entry() -> Service {
    Service {
        train: Some(SLOW),
        ..service("1A01", vec![start("06:05", 0, 1), finish_exit("07:00", 12)])
    }
}

#[test]
fn the_wait_before_the_next_train_in_is_added() {
    let s = entering(repeated(slow_entry(), 10.0, 2, 2));
    let expected = ActionDueView {
        headcode: "1A01".to_owned(),
        due: Due::Minutes(7.0),
        place: ActionPlace::Exit(cell(0, 0)),
        delayed: false,
    };
    assert_eq!(s.view().actions_due, [expected]);
}

#[test]
fn an_overdue_entry_counts_from_now() {
    let mut s = entering(slow_entry());
    s.state_mut().time = t("06:20");
    assert_eq!(listed(&s), ["1A01 2"]);
}

#[test]
fn an_entry_is_left_out_while_a_train_stands_in_the_exit() {
    let actions = vec![start("06:05", 0, 1), finish_exit("07:00", 12)];
    let mut s = entering(service("1A01", actions));
    add_other(&mut s, 1, 0);
    assert_eq!(listed(&s), NOTHING);
}

#[test]
fn an_entry_under_signaller_control_runs_at_the_signallers_speed() {
    let start = Action::StartNew(StartNew {
        warning: None,
        time: t("06:05"),
        rear: cell(0, 0),
        front: cell(1, 0),
        signaller_control: Some(true),
    });
    let s = entering(Service {
        train: Some(TrainSpec {
            signaller_speed_kmh: Some(SLOW_KMH),
            ..TRAIN
        }),
        ..service("1A01", vec![start])
    });
    assert_eq!(listed(&s), ["1A01 7"]);
}

#[test]
fn a_service_with_no_train_to_enter_is_left_out() {
    let trainless = takeover("1A01", vec![start("06:05", 0, 1)]);
    assert_eq!(listed(&entering(trainless)), NOTHING);
}

/// `count` trains, each before a red signal of its own, the first furthest from its signal.
fn many_trains(count: usize) -> Session {
    let block = format!("--{}>", plain(20));
    let mut s = session(&line(&format!("X{}-X", block.repeat(count))));
    for (i, rear) in (0..count).zip((1..).step_by(23)) {
        let id = s.add_train(cell(rear, 0), cell(rear + 1, 0));
        let train = s.train_mut(id);
        train.headcode = format!("1A{i:02}");
        train.max_speed = 9.0 + i as f64;
    }
    s
}

#[test]
fn the_list_runs_soonest_first_and_keeps_the_20_soonest() {
    let order = |count| -> Vec<String> {
        let actions = many_trains(count).view().actions_due;
        actions.into_iter().map(|action| action.headcode).collect()
    };
    assert_eq!(order(4), ["1A03", "1A02", "1A01", "1A00"]);
    let kept = order(22);
    assert_eq!(kept.len(), 20);
    assert!(!kept.contains(&"1A00".to_owned()));
    assert!(!kept.contains(&"1A01".to_owned()));
}

#[test]
fn the_list_is_sent_only_when_it_reads_differently() {
    let (mut s, _) = train_before(30);
    s.handle(SimCommand::Run);
    let mut last = s.view().actions_due;
    s.drain_changes();
    let mut sends = 0;
    for _ in 0..40 {
        s.advance(1.0);
        let sent = s.drain_changes().actions_due;
        assert_eq!(&s.view().actions_due, sent.as_ref().unwrap_or(&last));
        if let Some(sent) = sent {
            assert_ne!(sent, last);
            last = sent;
            sends += 1;
        }
    }
    assert!((1..10).contains(&sends), "sent {sends} times");
}
