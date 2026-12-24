//! A scripted ten second pan on the real display, which logs how far apart the
//! frames came and then quits.

use std::time::{Duration, Instant};

use gpui_kit::{App, Entity, Window};

use crate::{
    camera::{CELL_SIZE, Camera, MIN_ZOOM, WorldRect, vec2},
    map_view::MapView,
};

/// Each leg's zoom and name: the whole railway, then 40 point cells.
const LEGS: [(f64, &str); 2] = [(MIN_ZOOM, "whole railway"), (1.25, "40 point cells")];
const LEG: Duration = Duration::from_secs(5);
/// why: a hidden window gets no frames, and the script must still end.
const GIVE_UP: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Run {
    leg: usize,
    started: Option<Instant>,
    last: Option<Instant>,
    intervals: Vec<Duration>,
    painted: u64,
    cells: Vec<usize>,
}

pub fn run(map: Entity<MapView>, window: &mut Window, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(GIVE_UP).await;
        println!("fps: the frames stopped coming, so there is nothing to report");
        cx.update(|cx| cx.quit());
    })
    .detach();
    step(Run::default(), map, window);
}

fn step(mut run: Run, map: Entity<MapView>, window: &mut Window) {
    window.on_next_frame(move |window, cx| {
        let now = Instant::now();
        let Some(&(zoom, name)) = LEGS.get(run.leg) else {
            cx.quit();
            return;
        };
        let view = map.read(cx);
        let painted = view.painted().frames;
        let cells = view.painted().cells;
        let bounds = view.scene().bounds();
        let size = view.bounds().size;
        // why: the railway loads off the main thread, so wait until it is there.
        let Some(rect) = bounds.map(WorldRect::around) else {
            step(run, map, window);
            return;
        };
        let started = *run.started.get_or_insert_with(|| {
            run.painted = painted;
            now
        });
        if let Some(last) = run.last.replace(now) {
            run.intervals.push(now - last);
        }
        run.cells.push(cells);
        let along = (now - started).as_secs_f64() / LEG.as_secs_f64();
        if along >= 1.0 {
            report(name, &mut run, painted);
            run = Run {
                leg: run.leg + 1,
                ..Run::default()
            };
        } else {
            // why: there and back, so the leg ends where it began.
            let across = 1.0 - (2.0 * along - 1.0).abs();
            let (x, y) = if run.leg == 0 {
                (
                    rect.left + (rect.right - rect.left) * across,
                    (rect.top + rect.bottom) / 2.0,
                )
            } else {
                let path = map.read(cx).scene().path_across();
                let index = (across * path.len().saturating_sub(1) as f64) as usize;
                let (x, y) = path.get(index).copied().unwrap_or_default();
                (x * CELL_SIZE, -y * CELL_SIZE)
            };
            let pan = vec2(
                f64::from(f32::from(size.width)) / 2.0 - x * zoom,
                f64::from(f32::from(size.height)) / 2.0 - y * zoom,
            );
            map.update(cx, |map, cx| map.set_camera(Camera::new(zoom, pan), cx));
        }
        step(run, map, window);
    });
    // why: a next-frame callback alone does not ask for a frame.
    window.refresh();
}

fn report(name: &str, run: &mut Run, painted: u64) {
    run.intervals.sort();
    run.cells.sort_by_key(|&cells| cells);
    let at = |percent: usize| {
        let index = run.intervals.len() * percent / 100;
        run.intervals
            .get(index.min(run.intervals.len().saturating_sub(1)))
            .map_or(0.0, |interval| interval.as_secs_f64() * 1000.0)
    };
    println!(
        "fps, {name}: {} intervals, {} frames painted, median {:.2} ms, 95th {:.2} ms, 99th {:.2} ms, longest {:.2} ms, {} cells painted (median)",
        run.intervals.len(),
        painted - run.painted,
        at(50),
        at(95),
        at(99),
        at(100),
        run.cells
            .get(run.cells.len() / 2)
            .copied()
            .unwrap_or_default(),
    );
}
