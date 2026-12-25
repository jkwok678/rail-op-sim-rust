//! The train menu and the dialogs: what each sends, and where the keys and the focus go.

#![cfg(test)]

mod operate_window;

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext, point, px, test::TestWindowExt as _};
use indexmap::IndexMap;
use operate_window::{Window, click, frame, has, open, said, train, view};
use rail_session::{
    messages::{FromEngine, RequestId, ToEngine},
    operate_input::OperateIntent,
    session::TrainDialogKind,
};
use rail_sim::{
    types::{
        CommandResult, RunState, SimCommand, SimMessage, TrainId, TrainStatus, TrainTimetableRow,
        WaitReason,
    },
    view_types::{SignallerMode, TrainView},
};

const ID: TrainId = TrainId(1);

/// Presses and lets go of each key, as a focused button acts on the letting go.
fn keys(keystrokes: &'static str, cx: &mut VisualTestContext) {
    for key in keystrokes.split_whitespace() {
        frame(cx);
        let keystroke = gpui_kit::Keystroke::parse(key).unwrap();
        cx.simulate_event(gpui_kit::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    }
    frame(cx);
}

/// The request of the last command sent.
fn last_id(window: &Window) -> RequestId {
    window
        .fake
        .sent
        .borrow()
        .iter()
        .rev()
        .find_map(|message| match message {
            ToEngine::Command { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap()
}

fn row(time: &str, label: &str) -> TrainTimetableRow {
    TrainTimetableRow {
        time: Some(time.to_owned()),
        label: label.to_owned(),
        split: None,
    }
}

fn rows() -> IndexMap<TrainId, Vec<TrainTimetableRow>> {
    let rows = vec![
        row("06:00", "Enter at Up end"),
        row("06:05", "Call at Foo"),
        row("06:10", "Call at Bar"),
        row("06:20", "Exit at Down end"),
    ];
    IndexMap::from([(ID, rows)])
}

fn with_train(window: &Window, train: TrainView, cx: &mut VisualTestContext) {
    window.say(FromEngine::Timetables(rows()), cx);
    window.show(view(RunState::Running, vec![train]), cx);
}

fn menu_at(window: &Window, x: f32, y: f32, cx: &mut VisualTestContext) {
    window.act(cx, |session| session.open_train_menu(ID, x, y));
}

fn controlled() -> TrainView {
    TrainView {
        signaller_control: true,
        can_restore_timetable: true,
        ..train()
    }
}

/// Where each item comes in the menu.
const TAKE: usize = 0;
const RESTORE: usize = 1;
const MOVE: usize = 2;
const CHANGE: usize = 3;
const PASS: usize = 4;
const STEP: usize = 5;
const STOP: usize = 6;
const JOIN: usize = 7;
const REPAIR: usize = 8;

fn item(at: usize) -> (&'static str, usize) {
    ("train-menu-item", at)
}

#[gpui_kit::test]
fn each_order_of_the_menu_sends_its_command_and_closes_it(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    let waiting = TrainView {
        status: TrainStatus::Waiting,
        wait: Some(WaitReason::Signal),
        ..controlled()
    };
    let train_id = ID;
    let cases = [
        (train(), TAKE, SimCommand::TakeControl { train_id }),
        (
            controlled(),
            RESTORE,
            SimCommand::RestoreTimetable { train_id },
        ),
        (controlled(), MOVE, SimCommand::MoveForwards { train_id }),
        (
            controlled(),
            CHANGE,
            SimCommand::ChangeDirection { train_id },
        ),
        (waiting, PASS, SimCommand::PassRed { train_id }),
        (controlled(), STEP, SimCommand::StepForward { train_id }),
        (
            TrainView {
                signaller_mode: SignallerMode::Move,
                ..controlled()
            },
            STOP,
            SimCommand::Stop { train_id },
        ),
        (
            TrainView {
                train_ahead: true,
                ..controlled()
            },
            JOIN,
            SimCommand::SignallerJoin { train_id },
        ),
        (
            TrainView {
                failed: true,
                ..controlled()
            },
            REPAIR,
            SimCommand::RepairTrain { train_id },
        ),
        (
            TrainView {
                status: TrainStatus::Crashed,
                ..train()
            },
            // why: the items after the movements, none of which a wreck has to repair.
            12,
            SimCommand::RemoveTrain { train_id },
        ),
    ];
    for (train, at, command) in cases {
        with_train(&window, train, cx);
        menu_at(&window, 100.0, 100.0, cx);
        window.fake.take();
        click(item(at), cx);
        assert_eq!(window.fake.take(), [command]);
        assert!(!has("train-menu", cx));
    }
}

#[gpui_kit::test]
fn a_disabled_order_does_nothing(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    with_train(&window, train(), cx);
    menu_at(&window, 100.0, 100.0, cx);
    assert_eq!(said("train-menu", cx), "Controls for 1A01");
    window.fake.take();
    for at in [RESTORE, MOVE, CHANGE, PASS, STEP, STOP, JOIN] {
        click(item(at), cx);
        assert!(has("train-menu", cx), "{at}");
    }
    assert_eq!(window.fake.take(), []);
}

fn focused(at: usize, cx: &mut VisualTestContext) -> bool {
    frame(cx);
    cx.update(|window, _| window.find(item(at)).focused() == Some(true))
}

#[gpui_kit::test]
fn the_menu_is_worked_from_the_keyboard(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    with_train(&window, controlled(), cx);
    let before = cx.update(|window, cx| window.focused(cx));
    menu_at(&window, 100.0, 100.0, cx);
    keys("down", cx);
    assert!(focused(RESTORE, cx), "the first that can be chosen");
    keys("down", cx);
    assert!(focused(MOVE, cx));
    keys("up up", cx);
    assert!(focused(12, cx), "round to the last that can be");
    keys("home", cx);
    assert!(focused(RESTORE, cx));
    keys("end", cx);
    assert!(focused(12, cx));
    keys("home down p j =", cx);
    assert_eq!(window.fake.take(), [], "no key reaches what is behind");
    keys("enter", cx);
    assert_eq!(
        window.fake.take(),
        [SimCommand::MoveForwards { train_id: ID }]
    );
    assert!(!has("train-menu", cx));
    assert_eq!(cx.update(|window, cx| window.focused(cx)), before);

    menu_at(&window, 100.0, 100.0, cx);
    keys("escape", cx);
    assert!(!has("train-menu", cx));
    assert_eq!(cx.update(|window, cx| window.focused(cx)), before);
}

#[gpui_kit::test]
fn the_menu_stays_in_the_window_and_a_click_outside_closes_it(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    with_train(&window, train(), cx);
    let size = cx.update(|window, _| window.viewport_size());
    menu_at(&window, f32::from(size.width), f32::from(size.height), cx);
    let bounds = cx.update(|window, _| window.find("train-menu").bounds());
    assert_eq!(bounds.right(), size.width - px(8.));
    assert_eq!(bounds.bottom(), size.height - px(8.));
    cx.simulate_click(point(px(5.), px(5.)), Modifiers::default());
    frame(cx);
    assert!(!has("train-menu", cx));
}

#[gpui_kit::test]
fn every_dialog_can_be_given_up(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    let noted = TrainView {
        follow_on_service_ref: Some("2B02".to_owned()),
        ..train()
    };
    with_train(&window, noted, cx);
    let before = cx.update(|window, cx| window.focused(cx));
    window.fake.take();
    for kind in [
        TrainDialogKind::SkipActions,
        TrainDialogKind::BecomeNewService,
        TrainDialogKind::SetActionReminder,
        TrainDialogKind::SetReminder,
        TrainDialogKind::RemoveTrain,
    ] {
        for way in ["cancel", "close", "escape", "beside"] {
            window.act(cx, |session| session.open_train_dialog(kind, ID));
            assert!(has("dialog", cx), "{kind:?}");
            match way {
                "cancel" => click("dialog-cancel", cx),
                "close" => click("dialog-close", cx),
                "escape" => keys("escape", cx),
                _ => {
                    cx.simulate_click(point(px(5.), px(5.)), Modifiers::default());
                    frame(cx);
                }
            }
            assert!(!has("dialog", cx), "{kind:?} {way}");
            assert_eq!(cx.update(|window, cx| window.focused(cx)), before);
        }
    }
    assert_eq!(window.fake.take(), []);
}

#[gpui_kit::test]
fn each_dialog_sends_what_it_confirms(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    let noted = TrainView {
        follow_on_service_ref: Some("2B02".to_owned()),
        ..train()
    };
    with_train(&window, noted, cx);
    let train_id = ID;
    let cases = [
        (
            TrainDialogKind::SkipActions,
            SimCommand::SkipActions {
                train_id,
                to_index: 2,
            },
        ),
        (
            TrainDialogKind::SetActionReminder,
            SimCommand::SetActionReminder {
                train_id,
                index: 2,
                departure: false,
            },
        ),
        (
            TrainDialogKind::BecomeNewService,
            SimCommand::BecomeNewService { train_id },
        ),
        (
            TrainDialogKind::RemoveTrain,
            SimCommand::RemoveTrain { train_id },
        ),
    ];
    for (kind, command) in cases {
        window.act(cx, |session| session.open_train_dialog(kind, ID));
        window.fake.take();
        if matches!(
            kind,
            TrainDialogKind::SkipActions | TrainDialogKind::SetActionReminder
        ) {
            // why: the list starts on its first action, and the second is picked from the keyboard.
            let first = if kind == TrainDialogKind::SkipActions {
                "06:05 Call at Foo"
            } else {
                "06:00 Enter at Up end"
            };
            assert_eq!(said(("dialog-action", 0usize), cx), first);
            let second = if kind == TrainDialogKind::SkipActions {
                1
            } else {
                2
            };
            for _ in 0..second {
                keys("tab", cx);
            }
            keys("enter", cx);
        }
        click("dialog-confirm", cx);
        assert_eq!(window.fake.take(), [command], "{kind:?}");
        assert!(!has("dialog", cx));
    }
}

#[gpui_kit::test]
fn a_dialog_with_nothing_to_confirm_will_not(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    window.show(view(RunState::Running, vec![train()]), cx);
    window.fake.take();
    for kind in [
        TrainDialogKind::SkipActions,
        TrainDialogKind::SetActionReminder,
        TrainDialogKind::BecomeNewService,
    ] {
        window.act(cx, |session| session.open_train_dialog(kind, ID));
        click("dialog-confirm", cx);
        assert!(has("dialog", cx), "{kind:?}");
        keys("escape", cx);
    }
    assert_eq!(window.fake.take(), []);
}

#[gpui_kit::test]
fn a_note_is_typed_saved_and_cleared(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    with_train(&window, train(), cx);
    let open_note = |cx: &mut VisualTestContext| {
        window.act(cx, |session| {
            session.open_train_dialog(TrainDialogKind::SetReminder, ID);
        });
    };
    open_note(cx);
    assert!(!has("dialog-clear", cx));
    window.fake.take();
    frame(cx);
    // why: letters that are keys of the map and the session are only letters here.
    cx.simulate_input(" hold at platform 2 ");
    frame(cx);
    keys("enter", cx);
    assert_eq!(
        window.fake.take(),
        [SimCommand::SetReminder {
            train_id: ID,
            reminder: Some("hold at platform 2".to_owned()),
        }]
    );
    assert!(!has("dialog", cx));

    with_train(
        &window,
        TrainView {
            reminder: Some("old".to_owned()),
            ..train()
        },
        cx,
    );
    open_note(cx);
    cx.simulate_input("er");
    frame(cx);
    click("dialog-confirm", cx);
    assert!(matches!(
        window.fake.take().as_slice(),
        [SimCommand::SetReminder { reminder: Some(note), .. }] if note.len() == 5
    ));
    open_note(cx);
    click("dialog-clear", cx);
    assert_eq!(
        window.fake.take(),
        [SimCommand::SetReminder {
            train_id: ID,
            reminder: None,
        }]
    );
    open_note(cx);
    keys("escape", cx);
    assert!(!has("dialog", cx), "Escape leaves the field");
}

fn ask_to_lock(
    window: &Window,
    run: RunState,
    cx: &mut VisualTestContext,
) -> rail_core::timetable::Cell {
    let at = rail_core::timetable::Cell { gx: 1, gy: 1 };
    window.show(view(run, Vec::new()), cx);
    window.act(cx, |session| {
        session.apply_operate_intent(OperateIntent::CancelRoute { at });
    });
    let mut refused = CommandResult::refused("Too close.");
    refused.can_lock = true;
    let id = last_id(window);
    window.say(
        FromEngine::CommandResult {
            id,
            result: refused,
        },
        cx,
    );
    window.fake.take();
    at
}

#[gpui_kit::test]
fn the_lock_question_starts_the_clock_again_only_if_it_ran(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    for (run, resumed) in [(RunState::Running, true), (RunState::Paused, false)] {
        let at = ask_to_lock(&window, run, cx);
        assert_eq!(said("dialog", cx), "Lock this route?");
        assert!(
            cx.update(|window, _| window.find("lock-keep").focused() == Some(true)),
            "keeping the route is where the focus starts"
        );
        keys("p c space", cx);
        // why: space on the focused button keeps the route, and nothing else is heard.
        assert!(!has("dialog", cx));
        let expected: &[SimCommand] = if resumed { &[SimCommand::Run] } else { &[] };
        assert_eq!(window.fake.take(), expected);

        ask_to_lock(&window, run, cx);
        click("lock-route", cx);
        let mut expected = vec![SimCommand::CancelRoute { at, lock: true }];
        expected.extend(resumed.then_some(SimCommand::Run));
        assert_eq!(window.fake.take(), expected);
    }
}

#[gpui_kit::test]
fn the_message_box_holds_everything_until_it_is_acknowledged(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    with_train(&window, train(), cx);
    menu_at(&window, 100.0, 100.0, cx);
    let mut said_by_engine = view(RunState::Paused, vec![train()]);
    said_by_engine.message = Some(SimMessage {
        id: 7,
        text: "1A01 has arrived.".to_owned(),
    });
    window.show(said_by_engine.clone(), cx);
    assert!(!has("train-menu", cx));
    assert_eq!(said("dialog", cx), "The clock has stopped");
    assert_eq!(said("dialog-description", cx), "1A01 has arrived.");
    window.fake.take();
    let map = cx.read(|cx| window.shell.read(cx).map().clone());
    let camera = cx.read(|cx| map.read(cx).camera());
    keys("p . c f = - left up home cmd-s cmd-o ?", cx);
    assert_eq!(window.fake.take(), []);
    assert_eq!(cx.read(|cx| map.read(cx).camera()), camera);
    cx.read(|cx| {
        let app = window.shell.read(cx).app().read(cx);
        assert!(!app.saves_open() && !app.shortcuts_open());
    });
    for _ in 0..3 {
        keys("tab", cx);
        let inside = cx.update(|window, _| {
            ["message-ok", "dialog-close"]
                .iter()
                .any(|&id| window.find(id).focused() == Some(true))
        });
        assert!(inside, "Tab stays in the box");
    }
    keys("escape", cx);
    assert_eq!(window.fake.take(), [SimCommand::Acknowledge { id: 7 }]);
    click("message-ok", cx);
    assert_eq!(window.fake.take(), [SimCommand::Acknowledge { id: 7 }]);

    said_by_engine.run = RunState::Prestart;
    window.show(said_by_engine, cx);
    assert_eq!(said("dialog", cx), "Message");
    window.show(view(RunState::Prestart, vec![train()]), cx);
    assert!(!has("dialog", cx));
}

#[gpui_kit::test]
fn a_message_over_a_dialog_leaves_it_as_it_was(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    with_train(&window, train(), cx);
    window.act(cx, |session| {
        session.open_train_dialog(TrainDialogKind::SetReminder, ID);
    });
    cx.simulate_input("kept");
    frame(cx);
    let mut spoken = view(RunState::Paused, vec![train()]);
    spoken.message = Some(SimMessage {
        id: 1,
        text: "Wait.".to_owned(),
    });
    window.show(spoken, cx);
    keys("enter", cx);
    window.show(view(RunState::Running, vec![train()]), cx);
    window.fake.take();
    click("dialog-confirm", cx);
    assert!(matches!(
        window.fake.take().as_slice(),
        [SimCommand::SetReminder { reminder: Some(note), .. }] if note == "kept"
    ));
    window.act(cx, |session| {
        session.open_train_dialog(TrainDialogKind::RemoveTrain, ID);
    });
    window.show(view(RunState::Running, Vec::new()), cx);
    assert!(!has("dialog", cx), "it goes with its train");
}
