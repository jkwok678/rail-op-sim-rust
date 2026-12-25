use super::*;
use crate::context::testing::{Bench, train};
use crate::graph::{NodeId, Seg};
use crate::types::{SignallerOrder, TrainControl, WaitReason};

const ID: TrainId = TrainId(1);

fn seg(node: u32) -> Seg {
    Seg {
        node: NodeId(node),
        entry: 3,
        exit: 5,
    }
}

fn bench() -> Bench {
    let mut bench = Bench::new("X----X");
    let mut standing = train(1);
    standing.segs = vec![seg(1), seg(2)];
    bench.state.trains.push(standing);
    bench
}

fn told(bench: &mut Bench, cmd: &SimCommand) -> CommandResult {
    handle_train_command(&mut bench.ctx(), cmd).unwrap()
}

fn refusal(why: &str) -> CommandResult {
    CommandResult::refused(why)
}

#[test]
fn leaves_other_commands_alone() {
    let mut bench = bench();
    assert_eq!(
        handle_train_command(&mut bench.ctx(), &SimCommand::Run),
        None
    );
}

#[test]
fn refuses_a_train_that_is_not_there() {
    let mut bench = bench();
    let train_id = TrainId(9);
    for cmd in [
        SimCommand::TakeControl { train_id },
        SimCommand::RestoreTimetable { train_id },
        SimCommand::RemoveTrain { train_id },
    ] {
        assert_eq!(told(&mut bench, &cmd), refusal("Train not found."));
    }
}

#[test]
fn takes_a_standing_train_over_and_removes_it() {
    let mut bench = bench();
    let remove = SimCommand::RemoveTrain { train_id: ID };
    let first = refusal("Take signaller control before removing a train.");
    assert_eq!(told(&mut bench, &remove), first);

    let take = SimCommand::TakeControl { train_id: ID };
    assert!(told(&mut bench, &take).ok);
    let train = &bench.state.trains[ID];
    let TrainControl::Signaller { order, .. } = &train.control else {
        panic!("not under signaller control");
    };
    assert_eq!(*order, SignallerOrder::Stop);
    assert_eq!(train.wait, Some(WaitReason::Signaller));

    assert!(told(&mut bench, &remove).ok);
    assert!(bench.state.trains.is_empty());
}

#[test]
fn only_wrecks_are_kept_from_being_controlled() {
    let mut bench = bench();
    bench.state.trains[ID].status = TrainStatus::Derailed;
    let take = SimCommand::TakeControl { train_id: ID };
    assert_eq!(
        told(&mut bench, &take),
        refusal("Derailed trains cannot be controlled.")
    );
    assert!(told(&mut bench, &SimCommand::RemoveTrain { train_id: ID }).ok);
}

#[test]
fn does_not_step_a_train_that_has_no_power() {
    let mut bench = bench();
    told(&mut bench, &SimCommand::TakeControl { train_id: ID });
    bench.state.trains[ID].power_w = 0.0;
    let step = SimCommand::StepForward { train_id: ID };
    assert_eq!(told(&mut bench, &step), refusal("The train has no power."));
}

#[test]
fn a_reminder_is_trimmed_and_a_blank_one_clears_it() {
    let mut bench = bench();
    let mut set = |text: Option<&str>| {
        let cmd = SimCommand::SetReminder {
            train_id: ID,
            reminder: text.map(str::to_owned),
        };
        assert!(told(&mut bench, &cmd).ok);
        bench.state.trains[ID].reminder.clone()
    };
    assert_eq!(set(Some(" wait \u{feff}")), Some("wait".to_owned()));
    assert_eq!(set(Some("  ")), None);
    assert_eq!(set(Some("again")), Some("again".to_owned()));
    assert_eq!(set(None), None);
    assert!(bench.log_texts()[0].ends_with("1A01 reminder set: \"wait\""));
    assert!(bench.log_texts()[1].ends_with("1A01 reminder cleared"));
}
