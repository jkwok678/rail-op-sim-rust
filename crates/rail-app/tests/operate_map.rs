//! Operate mode on the map in a headless GPUI: what is drawn, when, and what the mouse says.

#![cfg(test)]

use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, base, point, px, test::TestWindowExt as _,
};
use rail_app::{
    art::ArtLibrary,
    camera::{CELL_SIZE, Camera, MIN_ZOOM, vec2},
    map_view::{Hover, MapEvent, MapView, Painted},
    piece_art::{PieceArt, PieceFlags},
    scene::MapScene,
    scene_builder::{self, Piece},
};
use rail_core::{
    enums::{StraightType, SwitchType},
    timetable::Cell,
    track::{Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_session::operate_input::ClickButton;
use rail_sim::{
    disruptions::{DisruptionLevel, FailureKind, RepairBand},
    types::{BarrierState, Counters, RouteKind, RunState, ScoringBasis, TrainId, TrainStatus},
    view_types::{
        DisruptionsView, FailureView, LevelCrossingView, PendingRouteView, SignalView,
        SignallerMode, SimView, TrainView, ViewSeg,
    },
};

/// Cells of a line along y = 0, with something of each kind a click tells apart.
const POINTS: i32 = 2;
const SIGNAL: i32 = 4;
const CROSSING: i32 = 6;
const EXIT: i32 = 8;

fn subtype(kind: TrackKind, name: &str) -> Subtype {
    Subtype::of_kind(kind)
        .into_iter()
        .find(|s| s.as_str() == name)
        .unwrap()
}

fn scene(art: &ArtLibrary) -> MapScene {
    let mut pieces = Vec::new();
    for x in -8..=EXIT {
        let (kind, name) = match x {
            POINTS => (TrackKind::Switch, "SWITCH3"),
            SIGNAL => (TrackKind::Signal, "SIGNALRIGHT"),
            EXIT => (TrackKind::Exit, "EXITRIGHT"),
            _ => (TrackKind::Straight, "STRAIGHTH"),
        };
        let options = TrackDataOptions {
            level_crossing: x == CROSSING,
            aspect: 4,
            ..TrackDataOptions::default()
        };
        pieces.push((x, TrackData::with_options(subtype(kind, name), options)));
    }
    scene_builder::build(
        &PieceArt::new(art).unwrap(),
        pieces.iter().map(|(x, data)| Piece {
            x: *x,
            y: 0,
            data,
            flags: PieceFlags::default(),
        }),
        [],
        [],
        [],
        [],
    )
}

type Events = Rc<RefCell<Vec<MapEvent>>>;

fn open(cx: &mut TestAppContext) -> (Entity<MapView>, Events, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let art = Arc::new(ArtLibrary::load().unwrap());
    let scene = Arc::new(scene(&art));
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let events = Events::default();
    let heard = events.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let map = cx.new(|_| MapView::new(scene, art));
        cx.subscribe(&map, move |_, _, event: &MapEvent, _| {
            heard.borrow_mut().push(*event);
        })
        .detach();
        *out.borrow_mut() = Some(map.clone());
        base::Root::new(map, window, cx)
    });
    let map = built.borrow_mut().take().unwrap();
    cx.update(|window, cx| window.render_frame(cx));
    look_at(&map, 1.0, (0.0, 0.0), cx);
    (map, events, cx)
}

fn look_at(map: &Entity<MapView>, zoom: f64, at: (f64, f64), cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        map.update(cx, |map, cx| {
            let size = map.bounds().size;
            let pan = vec2(
                f64::from(f32::from(size.width)) / 2.0 - at.0 * CELL_SIZE * zoom,
                f64::from(f32::from(size.height)) / 2.0 + at.1 * CELL_SIZE * zoom,
            );
            map.set_camera(Camera::new(zoom, pan), cx);
        });
    });
    cx.run_until_parked();
}

/// Where the middle of a cell is in the window.
fn spot(map: &Entity<MapView>, x: i32, y: i32, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.read(|cx| {
        let map = map.read(cx);
        let at = map.camera().grid_to_screen(f64::from(x), f64::from(y));
        map.bounds().origin + point(px(at.x as f32), px(at.y as f32))
    })
}

fn painted(map: &Entity<MapView>, cx: &mut VisualTestContext) -> Painted {
    cx.read(|cx| map.read(cx).painted())
}

fn show(map: &Entity<MapView>, view: &SimView, cx: &mut VisualTestContext) {
    let view = Arc::new(view.clone());
    cx.update(|_, cx| map.update(cx, |map, cx| map.set_view(Some(view), cx)));
    cx.run_until_parked();
}

/// Lets time pass a display frame at a time, running the frames asked for, and says how many were.
fn pass(cx: &mut VisualTestContext, time: Duration) -> usize {
    const FRAME: Duration = Duration::from_millis(10);
    let mut asked = 0;
    for _ in 0..time.as_millis() / FRAME.as_millis() {
        cx.executor().advance_clock(FRAME);
        cx.run_until_parked();
        asked += cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
    asked
}

fn seg(gx: i32, from: f64, to: f64) -> ViewSeg {
    ViewSeg {
        gx,
        gy: 0,
        entry: 3,
        exit: 5,
        from,
        to,
    }
}

fn train(segs: Vec<ViewSeg>) -> TrainView {
    TrainView {
        id: TrainId(7),
        headcode: "1A01".to_owned(),
        long_service_ref: Some("5-1A01".to_owned()),
        description: String::new(),
        status: TrainStatus::Running,
        wait: None,
        speed_kmh: 60.0,
        segs,
        next: String::new(),
        timetable_index: 0,
        arrived: false,
        working_done: false,
        signaller_control: true,
        signaller_mode: SignallerMode::Stop,
        can_restore_timetable: false,
        follow_on_service_ref: None,
        reminder: Some("Call on".to_owned()),
        calling_on_allowed: false,
        random_delay_mins: None,
        failed: false,
        train_ahead: false,
    }
}

fn view(time: f64, trains: Vec<TrainView>) -> SimView {
    SimView {
        time,
        run: RunState::Running,
        speed: 1.0,
        message: None,
        signals: Vec::new(),
        points: Vec::new(),
        level_crossings: Vec::new(),
        routes: Vec::new(),
        locked_routes: Vec::new(),
        pending_route: None,
        trains,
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

#[gpui_kit::test]
fn a_session_in_which_nothing_moves_draws_nothing(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    let standing = vec![train(vec![seg(-1, 0.0, 1.0), seg(0, 0.0, 0.5)])];
    show(&map, &view(0.0, standing.clone()), cx);
    assert_eq!(painted(&map, cx).trains, 1);
    let before = painted(&map, cx).frames;
    // why: the clock runs on with every train standing, and then stops.
    for tick in 1..20 {
        show(&map, &view(f64::from(tick) / 10.0, standing.clone()), cx);
        assert_eq!(pass(cx, Duration::from_millis(100)), 0);
    }
    assert_eq!(pass(cx, Duration::from_secs(5)), 0);
    assert_eq!(painted(&map, cx).frames, before);
}

#[gpui_kit::test]
fn a_moving_train_is_drawn_every_frame_until_it_arrives(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    show(&map, &view(0.0, vec![train(vec![seg(0, 0.0, 1.0)])]), cx);
    let before = painted(&map, cx).frames;
    show(&map, &view(0.1, vec![train(vec![seg(1, 0.0, 1.0)])]), cx);
    let asked = pass(cx, Duration::from_millis(500));
    assert!((8..=13).contains(&asked), "{asked}");
    let drawn = painted(&map, cx).frames - before;
    assert!((8..=15).contains(&drawn), "{drawn}");
    assert_eq!(pass(cx, Duration::from_secs(2)), 0);
    assert_eq!(painted(&map, cx).frames, before + drawn);
}

#[gpui_kit::test]
fn a_train_moving_out_of_sight_asks_for_no_frames(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    look_at(&map, 1.0, (500.0, 0.0), cx);
    show(&map, &view(0.0, vec![train(vec![seg(0, 0.0, 1.0)])]), cx);
    show(&map, &view(0.1, vec![train(vec![seg(1, 0.0, 1.0)])]), cx);
    assert_eq!(pass(cx, Duration::from_millis(500)), 0);
    // why: it has still arrived, as looking at it shows.
    look_at(&map, 1.0, (1.0, 0.0), cx);
    assert_eq!(pass(cx, Duration::from_millis(100)), 0);
    assert_eq!(painted(&map, cx).trains, 1);
}

#[gpui_kit::test]
fn a_route_being_set_flashes_and_then_stops(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    let mut pending = view(0.0, Vec::new());
    pending.pending_route = Some(PendingRouteView {
        kind: RouteKind::Preferred,
        segs: vec![seg(0, 0.0, 1.0)],
    });
    show(&map, &pending, cx);
    let before = painted(&map, cx).frames;
    pass(cx, Duration::from_millis(1000));
    assert_eq!(painted(&map, cx).frames - before, 4);
    show(&map, &view(1.0, Vec::new()), cx);
    let after = painted(&map, cx).frames;
    pass(cx, Duration::from_secs(2));
    assert_eq!(painted(&map, cx).frames, after);
}

#[gpui_kit::test]
fn a_failure_flashes_only_when_zoomed_out(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    let mut failed = view(0.0, Vec::new());
    failed.failures = vec![FailureView {
        gx: POINTS,
        gy: 0,
        kind: FailureKind::Points,
        repair: RepairBand::Unknown,
    }];
    show(&map, &failed, cx);
    let before = painted(&map, cx).frames;
    pass(cx, Duration::from_secs(1));
    assert_eq!(painted(&map, cx).frames, before);
    look_at(&map, MIN_ZOOM, (0.0, 0.0), cx);
    let before = painted(&map, cx).frames;
    pass(cx, Duration::from_secs(1));
    assert_eq!(painted(&map, cx).frames - before, 4);
}

#[gpui_kit::test]
fn signals_points_and_crossings_show_their_state(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    let art = |x, cx: &mut VisualTestContext| cx.read(|cx| map.read(cx).art_at(x, 0));
    let usual = [art(SIGNAL, cx), art(POINTS, cx), art(CROSSING, cx)];
    let mut state = view(0.0, Vec::new());
    state.signals = vec![SignalView {
        gx: SIGNAL,
        gy: 0,
        subtype: rail_core::enums::SignalType::SignalRight,
        aspect: 3,
        aspects: 4,
        calling_on: false,
        failed: false,
    }];
    state.points = vec![rail_sim::view_types::PointsView {
        gx: POINTS,
        gy: 0,
        subtype: SwitchType::Switch3,
        a: 3,
        b: 5,
    }];
    state.level_crossings = vec![LevelCrossingView {
        subtype: StraightType::StraightH,
        cells: vec![Cell {
            gx: CROSSING,
            gy: 0,
        }],
        barriers: BarrierState::Down,
        manual: false,
        forgotten: false,
    }];
    show(&map, &state, cx);
    assert_eq!(art(SIGNAL, cx), ["signalRightGreen.svg"]);
    assert_eq!(
        art(POINTS, cx),
        ["switchGapped3.svg", "switchStraight3.svg"]
    );
    assert_eq!(art(CROSSING, cx), ["straightH.svg", "levelCrossingV.svg"]);
    cx.update(|_, cx| map.update(cx, |map, cx| map.set_view(None, cx)));
    cx.run_until_parked();
    assert_eq!([art(SIGNAL, cx), art(POINTS, cx), art(CROSSING, cx)], usual);
}

#[gpui_kit::test]
fn long_references_show_when_wanted_and_close_enough_to_read(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    show(&map, &view(0.0, vec![train(vec![seg(0, 0.0, 1.0)])]), cx);
    assert_eq!(painted(&map, cx).long_refs, 0);
    cx.update(|_, cx| map.update(cx, |map, cx| map.show_long_refs(true, cx)));
    cx.run_until_parked();
    assert_eq!(painted(&map, cx).long_refs, 1);
    look_at(&map, 0.5, (0.0, 0.0), cx);
    assert_eq!(painted(&map, cx).long_refs, 0);
}

fn clicks(events: &Events) -> Vec<rail_session::operate_input::OperateClick> {
    events
        .borrow()
        .iter()
        .filter_map(|event| match event {
            MapEvent::Clicked(click, _) => Some(*click),
            MapEvent::Hovered(_) => None,
        })
        .collect()
}

#[gpui_kit::test]
fn a_click_says_what_is_there(cx: &mut TestAppContext) {
    let (map, events, cx) = open(cx);
    show(&map, &view(0.0, vec![train(vec![seg(0, 0.0, 1.0)])]), cx);
    let none = Modifiers::default();
    for x in [0, POINTS, SIGNAL, CROSSING, EXIT, 20] {
        let at = spot(&map, x, 0, cx);
        cx.simulate_click(at, none);
    }
    let got: Vec<_> = clicks(&events)
        .iter()
        .map(|c| {
            (
                c.cell.gx,
                c.on_points,
                c.on_crossing,
                c.on_track,
                c.ends_route,
                c.train_id,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (0, false, false, true, false, Some(TrainId(7))),
            (POINTS, true, false, true, false, None),
            (SIGNAL, false, false, true, true, None),
            (CROSSING, false, true, true, false, None),
            (EXIT, false, false, true, true, None),
            (20, false, false, false, false, None),
        ]
    );
    let at = spot(&map, 0, 0, cx);
    events.borrow_mut().clear();
    cx.simulate_mouse_down(at, MouseButton::Right, none);
    cx.simulate_mouse_up(at, MouseButton::Right, none);
    let [click] = clicks(&events)[..] else {
        panic!("one right click: {:?}", events.borrow());
    };
    assert_eq!(click.button, ClickButton::Right);
    assert_eq!(click.screen_x, f32::from(at.x));
}

#[gpui_kit::test]
fn a_press_that_moves_pans_and_is_not_a_click(cx: &mut TestAppContext) {
    let (map, events, cx) = open(cx);
    let none = Modifiers::default();
    let start = spot(&map, 0, 0, cx);
    let camera = |cx: &mut VisualTestContext| cx.read(|cx| map.read(cx).camera());
    let before = camera(cx);

    cx.simulate_mouse_down(start, MouseButton::Left, none);
    cx.simulate_mouse_move(start + point(px(3.), px(0.)), MouseButton::Left, none);
    cx.simulate_mouse_up(start + point(px(3.), px(0.)), MouseButton::Left, none);
    assert_eq!(camera(cx), before);
    assert_eq!(clicks(&events).len(), 1);

    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        events.borrow_mut().clear();
        let end = start + point(px(40.), px(10.));
        cx.simulate_mouse_down(start, button, none);
        cx.simulate_mouse_move(end, button, none);
        cx.simulate_mouse_up(end, button, none);
        assert_eq!(clicks(&events), [], "{button:?}");
    }
    assert_eq!(camera(cx).pan().x - before.pan().x, 80.0);
}

fn hovers(events: &Events) -> Vec<Option<Hover>> {
    events
        .borrow_mut()
        .drain(..)
        .filter_map(|event| match event {
            MapEvent::Hovered(hover) => Some(hover),
            MapEvent::Clicked(..) => None,
        })
        .collect()
}

#[gpui_kit::test]
fn hovering_is_told_only_when_what_is_under_the_pointer_changes(cx: &mut TestAppContext) {
    let (map, events, cx) = open(cx);
    let none = Modifiers::default();
    let at = spot(&map, 0, 0, cx);
    let exit = spot(&map, EXIT, 0, cx);
    let empty = spot(&map, 0, 4, cx);
    cx.simulate_mouse_move(at, None, none);
    let [Some(track)] = hovers(&events)[..] else {
        panic!("track under the pointer");
    };
    assert!(track.track && !track.exit && track.train.is_none());
    cx.simulate_mouse_move(at + point(px(5.), px(0.)), None, none);
    assert_eq!(hovers(&events), []);

    // why: the train comes to a pointer that has not moved.
    let mut state = view(0.0, vec![train(vec![seg(0, 0.0, 1.0)])]);
    state.failures = vec![FailureView {
        gx: 0,
        gy: 0,
        kind: FailureKind::Track,
        repair: RepairBand::Unknown,
    }];
    show(&map, &state, cx);
    let [Some(found)] = hovers(&events)[..] else {
        panic!("the train under the pointer");
    };
    assert_eq!((found.train, found.failure), (Some(TrainId(7)), true));

    cx.simulate_mouse_move(exit, None, none);
    let [Some(over)] = hovers(&events)[..] else {
        panic!("the exit under the pointer");
    };
    assert!(over.exit);
    cx.simulate_mouse_move(empty, None, none);
    assert_eq!(hovers(&events), [None]);
}

#[gpui_kit::test]
fn the_map_can_be_taken_to_a_cell_and_home_again(cx: &mut TestAppContext) {
    let (map, _, cx) = open(cx);
    let home = {
        cx.update(|_, cx| map.update(cx, |map, cx| map.go_home(cx)));
        cx.run_until_parked();
        cx.read(|cx| map.read(cx).camera())
    };
    look_at(&map, 0.5, (0.0, 0.0), cx);
    let middle = cx.read(|cx| map.read(cx).bounds().center());
    let cell = Cell { gx: 40, gy: -3 };
    let off_middle = |cx: &mut VisualTestContext| {
        let at = spot(&map, cell.gx, cell.gy, cx) - middle;
        f32::from(at.x).abs() + f32::from(at.y).abs()
    };
    cx.update(|_, cx| map.update(cx, |map, cx| map.centre_on(cell, cx)));
    cx.run_until_parked();
    assert!(off_middle(cx) < 0.1);
    assert_eq!(cx.read(|cx| map.read(cx).camera().zoom()), 0.5);

    look_at(&map, 0.5, (0.0, 0.0), cx);
    cx.update(|_, cx| map.update(cx, |map, cx| map.show_cell_close_up(cell, cx)));
    cx.run_until_parked();
    assert!(off_middle(cx) < 0.1);
    assert_eq!(cx.read(|cx| map.read(cx).camera().zoom()), 1.0);

    cx.update(|_, cx| map.update(cx, |map, cx| map.go_home(cx)));
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| map.read(cx).camera()), home);
}
