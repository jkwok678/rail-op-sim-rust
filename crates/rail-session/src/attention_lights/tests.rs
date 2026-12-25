use rail_core::enums::StraightType;
use rail_core::timetable::Cell;
use rail_sim::types::{BarrierState, TrainStatus, WaitReason};
use rail_sim::view_types::{LevelCrossingView, SimView, TrainView};

use super::*;
use crate::test_fixtures::{sim_view, train_view};

fn train(status: TrainStatus, wait: Option<WaitReason>) -> TrainView {
    TrainView {
        status,
        wait,
        ..train_view()
    }
}

fn waiting(wait: WaitReason) -> TrainView {
    train(TrainStatus::Waiting, Some(wait))
}

#[test]
fn raises_no_light_for_an_ordinary_train() {
    for train in [
        train_view(),
        train(TrainStatus::Dwelling, None),
        train(TrainStatus::Finished, None),
        waiting(WaitReason::Train),
    ] {
        assert_eq!(train_attention(&train), None, "{train:?}");
    }
}

#[test]
fn maps_a_crash_a_derailment_and_a_spad_to_their_lights() {
    for (status, light) in [
        (TrainStatus::Crashed, AttentionLight::Crash),
        (TrainStatus::Derailed, AttentionLight::Derail),
        (TrainStatus::Spad, AttentionLight::Spad),
    ] {
        assert_eq!(train_attention(&train(status, None)), Some(light));
    }
}

#[test]
fn lights_a_failed_train_even_as_it_coasts_unless_wrecked() {
    for (status, light) in [
        (TrainStatus::Running, AttentionLight::Failed),
        (TrainStatus::Dwelling, AttentionLight::Failed),
        (TrainStatus::Crashed, AttentionLight::Crash),
    ] {
        let failed = TrainView {
            failed: true,
            ..train(status, None)
        };
        assert_eq!(train_attention(&failed), Some(light));
    }
}

#[test]
fn lights_the_call_on_light_for_a_train_that_can_be_called_on() {
    let stopped = waiting(WaitReason::Signal);
    assert_eq!(train_attention(&stopped), Some(AttentionLight::SignalStop));
    let callable = TrainView {
        calling_on_allowed: true,
        ..stopped
    };
    assert_eq!(train_attention(&callable), Some(AttentionLight::CallOn));
    let moving = TrainView {
        status: TrainStatus::Running,
        ..callable
    };
    assert_eq!(train_attention(&moving), None);
}

#[test]
fn lights_buffers_only_for_a_train_on_its_timetable() {
    let at_buffers = waiting(WaitReason::Buffers);
    assert_eq!(train_attention(&at_buffers), Some(AttentionLight::Buffers));
    let controlled = TrainView {
        signaller_control: true,
        ..at_buffers
    };
    assert_eq!(train_attention(&controlled), None);
    let dwelling = train(TrainStatus::Dwelling, Some(WaitReason::Buffers));
    assert_eq!(train_attention(&dwelling), None);
}

#[test]
fn lights_each_state_once_in_railos_order() {
    assert!(attention_lights(None).is_empty());
    assert!(attention_lights(Some(&sim_view())).is_empty());
    let view = SimView {
        trains: vec![
            waiting(WaitReason::Signal),
            waiting(WaitReason::Signal),
            train(TrainStatus::Crashed, None),
        ],
        ..sim_view()
    };
    assert_eq!(
        attention_lights(Some(&view)),
        [AttentionLight::Crash, AttentionLight::SignalStop]
    );
}

#[test]
fn lights_the_crossing_while_a_hand_lowered_one_is_forgotten() {
    let view = |forgotten| SimView {
        level_crossings: vec![LevelCrossingView {
            subtype: StraightType::StraightH,
            cells: vec![Cell { gx: 3, gy: 0 }],
            barriers: BarrierState::Down,
            manual: true,
            forgotten,
        }],
        ..sim_view()
    };
    assert_eq!(
        attention_lights(Some(&view(true))),
        [AttentionLight::Crossing]
    );
    assert!(attention_lights(Some(&view(false))).is_empty());
}
