use super::*;
use crate::test_fixtures::{seg, sim_view, train_view};

fn cell(gx: i32, from: f64, to: f64) -> ViewSeg {
    seg(gx, 0, from, to)
}

fn whole(gx: i32) -> ViewSeg {
    cell(gx, 0.0, 1.0)
}

/// A two-cell train on straight track heading right, its front `front` cells along.
fn train_at(front: f64) -> Vec<ViewSeg> {
    let rear = front - 2.0;
    let mut segs = Vec::new();
    let mut gx = rear.floor() as i32;
    while f64::from(gx) < front {
        let at = f64::from(gx);
        segs.push(cell(gx, (rear - at).max(0.0), (front - at).min(1.0)));
        gx += 1;
    }
    segs
}

fn front_of(segs: &[ViewSeg]) -> f64 {
    let last = segs.last().unwrap();
    f64::from(last.gx) + last.to
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

fn slide(from: &[ViewSeg], to: &[ViewSeg], fraction: f64) -> Vec<ViewSeg> {
    slide_between(from, to).unwrap().at(fraction)
}

#[test]
fn starts_and_ends_exactly_at_the_two_updates() {
    let from = [whole(0), whole(1)];
    let to = [cell(0, 0.5, 1.0), whole(1), cell(2, 0.0, 0.5)];
    assert_eq!(slide(&from, &to, 0.0), from);
    assert_eq!(slide(&from, &to, 1.0), to);
}

#[test]
fn keeps_a_trains_length_and_stays_between_the_two_updates() {
    for start in (200..=400).step_by(13) {
        for moved in (1..=190).step_by(17) {
            for percent in (1..=99).step_by(14) {
                let a = f64::from(start) / 100.0;
                let b = f64::from(start + moved) / 100.0;
                let t = f64::from(percent) / 100.0;
                let segs = slide(&train_at(a), &train_at(b), t);
                close(segs.iter().map(|s| s.to - s.from).sum(), 2.0);
                close(front_of(&segs), a + (b - a) * t);
            }
        }
    }
}

#[test]
fn slides_on_into_the_next_cell_when_the_updates_share_none() {
    let segs = slide(&[whole(0), whole(1)], &[whole(2), whole(3)], 0.5);
    assert_eq!(segs, [whole(1), whole(2)]);
}

#[test]
fn follows_linked_track_across_the_map() {
    let far = ViewSeg {
        gy: 12,
        ..whole(40)
    };
    let segs = slide(&[whole(0), whole(1)], &[whole(1), far], 0.5);
    assert_eq!(
        segs,
        [cell(0, 0.5, 1.0), whole(1), ViewSeg { to: 0.5, ..far }]
    );
}

#[test]
fn has_nothing_to_slide_when_a_train_cannot() {
    let pair = vec![whole(0), whole(1)];
    let turned = |gx| ViewSeg {
        entry: 5,
        exit: 3,
        ..whole(gx)
    };
    let cases: [(&str, Vec<ViewSeg>, Vec<ViewSeg>); 7] = [
        ("stands still", pair.clone(), pair.clone()),
        ("reverses", pair.clone(), vec![turned(1), turned(0)]),
        ("turns up elsewhere", pair.clone(), vec![whole(8), whole(9)]),
        (
            "turns up beside its track",
            pair.clone(),
            vec![ViewSeg { gy: 1, ..whole(2) }],
        ),
        (
            "takes another way",
            pair.clone(),
            vec![
                whole(0),
                ViewSeg {
                    exit: 8,
                    ..whole(1)
                },
            ],
        ),
        ("has left", pair.clone(), vec![]),
        ("was not on the railway", vec![], vec![whole(0)]),
    ];
    for (why, from, to) in cases {
        assert_eq!(slide_between(&from, &to), None, "{why}");
    }
}

fn train(front: f64) -> TrainView {
    TrainView {
        segs: train_at(front),
        ..train_view()
    }
}

fn at(time: f64, speed: f64, trains: Vec<TrainView>) -> Option<Arc<SimView>> {
    let mut view = sim_view();
    (view.time, view.speed, view.trains) = (time, speed, trains);
    Some(Arc::new(view))
}

fn front(trains: Option<Vec<TrainView>>) -> f64 {
    front_of(&trains.unwrap()[0].segs)
}

#[test]
fn shows_the_first_update_at_once_and_later_ones_by_sliding_to_them() {
    let mut motion = TrainMotion::default();
    close(front(motion.show(at(0.0, 1.0, vec![train(2.0)]))), 2.0);
    assert_eq!(motion.show(at(0.1, 1.0, vec![train(3.0)])), None);
    close(front(motion.advance(50.0)), 2.5);
    close(front(motion.advance(50.0)), 3.0);
}

#[test]
fn draws_nothing_once_it_has_caught_up_or_while_no_train_moves() {
    let mut motion = TrainMotion::default();
    motion.show(at(0.0, 1.0, vec![train(2.0)]));
    assert_eq!(motion.advance(50.0), None);
    motion.show(at(0.1, 1.0, vec![train(2.0)]));
    assert!(!motion.moving(|_| true));
    assert_eq!(motion.advance(50.0), None);
    assert!(motion.advance(60.0).is_some());
    assert_eq!(motion.advance(50.0), None);
    assert_eq!(motion.next_due_ms(), None);
}

#[test]
fn says_whether_a_train_moves_where_it_is_looked_for() {
    let mut motion = TrainMotion::default();
    motion.show(at(0.0, 1.0, vec![train(2.0)]));
    motion.show(at(0.1, 1.0, vec![train(3.0)]));
    assert!(motion.moving(|seg| seg.gx == 2));
    assert!(!motion.moving(|seg| seg.gx == 9));
    close(motion.next_due_ms().unwrap(), 100.0);
}

#[test]
fn plays_at_the_sessions_speed() {
    let mut motion = TrainMotion::default();
    motion.show(at(0.0, 16.0, vec![train(2.0)]));
    motion.show(at(1.6, 16.0, vec![train(3.0)]));
    close(front(motion.advance(50.0)), 2.5);
}

#[test]
fn finishes_the_move_when_the_clock_is_paused() {
    let mut motion = TrainMotion::default();
    motion.show(at(0.0, 1.0, vec![train(2.0)]));
    let mut paused = sim_view();
    (paused.time, paused.run) = (0.1, rail_sim::types::RunState::Paused);
    paused.trains = vec![train(3.0)];
    motion.show(Some(Arc::new(paused)));
    close(front(motion.advance(200.0)), 3.0);
    assert_eq!(motion.advance(16.0), None);
}

#[test]
fn shows_a_commands_result_at_once_while_the_clock_stands_still() {
    let mut motion = TrainMotion::default();
    motion.show(at(5.0, 1.0, vec![train(2.0)]));
    let renamed = TrainView {
        headcode: "9Z99".to_owned(),
        ..train(2.0)
    };
    let shown = motion.show(at(5.0, 1.0, vec![renamed])).unwrap();
    assert_eq!(shown[0].headcode, "9Z99");
}

#[test]
fn keeps_a_train_until_the_update_without_it_is_due() {
    let mut motion = TrainMotion::default();
    motion.show(at(0.0, 1.0, vec![train(2.0)]));
    motion.show(at(0.1, 1.0, vec![]));
    assert_eq!(motion.advance(50.0), None);
    assert_eq!(motion.advance(50.0), Some(vec![]));
}

#[test]
fn moves_a_steady_train_steadily_when_updates_come_unevenly() {
    let mut motion = TrainMotion::default();
    let speed = 0.5;
    motion.show(at(0.0, 1.0, vec![train(2.0)]));
    let mut steps = Vec::new();
    let mut last = 2.0;
    for ms in (16..10_000).step_by(16) {
        // why: the engine publishes every seventh frame, in whole tenths of a second.
        if ms % 112 == 0 {
            let time = f64::from(ms / 100) / 10.0;
            motion.show(at(time, 1.0, vec![train(2.0 + time * speed)]));
        }
        let now = motion
            .advance(16.0)
            .map_or(last, |trains| front(Some(trains)));
        if ms > 3000 {
            steps.push(now - last);
        }
        last = now;
    }
    for step in steps {
        close(step, 0.016 * speed);
    }
}

#[test]
fn skips_ahead_when_too_many_updates_are_waiting() {
    let mut motion = TrainMotion::default();
    motion.show(at(0.0, 1.0, vec![train(2.0)]));
    for n in 1..=3 {
        let view = at(f64::from(n) / 10.0, 1.0, vec![train(f64::from(2 + n))]);
        assert_eq!(motion.show(view), None);
    }
    close(front(motion.show(at(0.4, 1.0, vec![train(6.0)]))), 3.0);
}

#[test]
fn starts_again_when_the_view_goes_or_the_clock_goes_back() {
    let mut motion = TrainMotion::default();
    motion.show(at(9.0, 1.0, vec![train(2.0)]));
    assert_eq!(motion.show(None), Some(vec![]));
    motion.show(at(9.0, 1.0, vec![train(2.0)]));
    close(front(motion.show(at(1.0, 1.0, vec![train(7.0)]))), 7.0);
}
