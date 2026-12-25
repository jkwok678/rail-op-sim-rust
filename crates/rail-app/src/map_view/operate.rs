//! Operate mode on the map: what a view changes, what flashes and what slides.

use std::{collections::BTreeMap, sync::Arc, time::Duration, time::Instant};

use gpui_kit::{Context, Task};
use rail_core::timetable::Cell;
use rail_session::{
    operate_art::{crossing_art, crossings_flashing, operate_art},
    operate_geometry::{Point, joined_paths},
    train_motion::TrainMotion,
};
use rail_sim::{
    types::RouteKind,
    view_types::{SimView, TrainView, ViewSeg},
};

use super::MapView;
use crate::{
    art::ArtId,
    camera::{DEFAULT_ZOOM, ZOOMED_OUT, vec2},
};

const FLASH: Duration = Duration::from_millis(250);

pub(super) struct RouteBand {
    pub(super) kind: RouteKind,
    pub(super) pieces: Vec<Vec<Point>>,
}

pub(super) struct LockBand {
    pub(super) pieces: Vec<Vec<Point>>,
    pub(super) cells: Vec<Cell>,
}

/// What operate mode draws over the railway, worked out only when its part of the view changes.
#[derive(Default)]
pub(super) struct Operate {
    pub(super) view: Option<Arc<SimView>>,
    motion: TrainMotion,
    /// The trains where they are drawn.
    pub(super) trains: Vec<TrainView>,
    /// When the trains were last moved on.
    ticked: Option<Instant>,
    pub(super) marks: Vec<Cell>,
    pub(super) long_refs: bool,
    pub(super) flash_on: FlashPhase,
    flashing: Option<Task<()>>,
    /// why: moves the trains on to the next update when none slides where it can be seen, which needs no frames.
    arrival: Option<Task<()>>,
    /// Art drawn in place of a cell's own, by its place in the scene.
    pub(super) swaps: BTreeMap<usize, Arc<[ArtId]>>,
    /// Level crossings' art, by its place in the scene. `None` hides one.
    pub(super) crossings: BTreeMap<usize, Option<ArtId>>,
    pub(super) routes: Vec<RouteBand>,
    pub(super) locks: Vec<LockBand>,
    pub(super) pending: Option<RouteBand>,
}

/// Which half of a flash it is. It starts lit.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum FlashPhase {
    #[default]
    Lit,
    Dark,
}

fn band(kind: RouteKind, segs: &[ViewSeg]) -> RouteBand {
    RouteBand {
        kind,
        pieces: joined_paths(segs),
    }
}

fn is_flashing(view: &SimView) -> bool {
    view.pending_route.is_some() || !view.failures.is_empty() || crossings_flashing(view)
}

impl MapView {
    pub(super) fn view(&self) -> Option<&SimView> {
        self.operate.view.as_deref()
    }

    /// Shows the session's latest view, or with `None` leaves operate mode.
    pub fn set_view(&mut self, view: Option<Arc<SimView>>, cx: &mut Context<Self>) {
        if self.operate.view.as_ref().map(Arc::as_ptr) == view.as_ref().map(Arc::as_ptr) {
            return;
        }
        let mut changed = self.tick(cx.background_executor().now());
        let old = std::mem::replace(&mut self.operate.view, view.clone());
        let old = old.as_deref();
        let new = view.as_deref();
        // why: the engine hands over whole views, so each section is compared with the last.
        macro_rules! differs {
            ($($field:ident),+) => {
                old.map(|v| ($(&v.$field),+)) != new.map(|v| ($(&v.$field),+))
            };
        }
        if differs!(signals, points) {
            changed |= self.swap_art();
        }
        if differs!(level_crossings) {
            changed |= self.swap_crossings();
        }
        if differs!(routes) {
            self.operate.routes = new
                .iter()
                .flat_map(|v| &v.routes)
                .map(|route| band(route.kind, &route.segs))
                .collect();
            changed = true;
        }
        if differs!(locked_routes) {
            self.operate.locks = new
                .iter()
                .flat_map(|v| &v.locked_routes)
                .map(|lock| LockBand {
                    pieces: joined_paths(&lock.segs),
                    cells: lock
                        .segs
                        .iter()
                        .map(|s| Cell { gx: s.gx, gy: s.gy })
                        .collect(),
                })
                .collect();
            changed = true;
        }
        if differs!(pending_route) {
            self.operate.pending = new
                .and_then(|v| v.pending_route.as_ref())
                .map(|route| band(route.kind, &route.segs));
            changed = true;
        }
        if differs!(failures) {
            changed = true;
        }
        if let Some(trains) = self.operate.motion.show(view) {
            changed |= self.move_trains(trains);
        }
        self.sync_flashing(cx);
        self.rehover(cx);
        // why: the marks show only while there is a view.
        changed |= !self.operate.marks.is_empty() && old.is_some() != self.view().is_some();
        if changed || self.trains_moving() {
            cx.notify();
        } else {
            self.await_arrival(cx);
        }
    }

    /// Rings the start and via points of a half-made route.
    pub fn set_route_marks(&mut self, marks: Vec<Cell>, cx: &mut Context<Self>) {
        if self.operate.marks != marks {
            self.operate.marks = marks;
            cx.notify();
        }
    }

    /// Whether long service references are wanted. They show only when zoomed in enough to read.
    pub fn show_long_refs(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.operate.long_refs != shown {
            self.operate.long_refs = shown;
            cx.notify();
        }
    }

    /// Puts signals on the right of their track instead of the left.
    pub fn set_signals_on_right(&mut self, on_right: bool, cx: &mut Context<Self>) {
        if self.signals_on_right != on_right {
            self.signals_on_right = on_right;
            // why: the baked art is of the other side.
            self.palette = None;
            cx.notify();
        }
    }

    /// Brings a cell to the middle, at the zoom the map is at.
    pub fn centre_on(&mut self, cell: Cell, cx: &mut Context<Self>) {
        // why: before the map is first laid out there is no middle to bring it to.
        if self.framing.is_some() {
            self.centre_next = Some(cell);
            cx.notify();
            return;
        }
        self.change(
            |camera, viewport| {
                let at = camera.grid_to_screen(f64::from(cell.gx), f64::from(cell.gy));
                camera.pan_by(vec2(viewport.x / 2.0 - at.x, viewport.y / 2.0 - at.y));
            },
            cx,
        );
    }

    /// As [`Self::centre_on`], zooming in if the cell would be hard to pick out.
    pub fn show_cell_close_up(&mut self, cell: Cell, cx: &mut Context<Self>) {
        self.change(
            |camera, viewport| {
                if camera.zoom() < DEFAULT_ZOOM {
                    camera.zoom_to(DEFAULT_ZOOM, vec2(viewport.x / 2.0, viewport.y / 2.0));
                }
            },
            cx,
        );
        self.centre_on(cell, cx);
    }

    /// Centres on a train's front.
    pub fn show_train(&mut self, train: &TrainView, cx: &mut Context<Self>) {
        if let Some(front) = train.segs.last() {
            self.centre_on(
                Cell {
                    gx: front.gx,
                    gy: front.gy,
                },
                cx,
            );
        }
    }

    pub(super) fn zoomed_out(&self) -> bool {
        self.camera.zoom() <= ZOOMED_OUT
    }

    /// Works the art of signals and points out again. Says whether it differs.
    pub(super) fn swap_art(&mut self) -> bool {
        let swaps = operate_art(self.view())
            .into_iter()
            .filter_map(|(cell, files)| {
                let base = self.scene.tracks.get(&(cell.gx, cell.gy))?.base?;
                // why: a missing file leaves the usual art.
                let ids: Option<Arc<[ArtId]>> =
                    files.iter().map(|file| self.art.id(file).ok()).collect();
                Some((base, ids?))
            })
            .collect();
        let changed = self.operate.swaps != swaps;
        self.operate.swaps = swaps;
        changed
    }

    pub(super) fn swap_crossings(&mut self) -> bool {
        let lit = self.operate.flash_on == FlashPhase::Lit;
        let crossings = crossing_art(self.view(), lit, self.zoomed_out())
            .into_iter()
            .filter_map(|(cell, file)| {
                let at = self.scene.tracks.get(&(cell.gx, cell.gy))?.crossing?;
                match file {
                    Some(file) => Some((at, Some(self.art.id(&file).ok()?))),
                    None => Some((at, None)),
                }
            })
            .collect();
        let changed = self.operate.crossings != crossings;
        self.operate.crossings = crossings;
        changed
    }

    fn sync_flashing(&mut self, cx: &mut Context<Self>) {
        if !self.view().is_some_and(is_flashing) {
            self.operate.flashing = None;
        } else if self.operate.flashing.is_none() {
            self.operate.flashing = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(FLASH).await;
                    // why: fails only once the map has gone.
                    if this.update(cx, |this, cx| this.flash(cx)).is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn flash(&mut self, cx: &mut Context<Self>) {
        self.operate.flash_on = match self.operate.flash_on {
            FlashPhase::Lit => FlashPhase::Dark,
            FlashPhase::Dark => FlashPhase::Lit,
        };
        let crossings = self.swap_crossings();
        // why: a failure's outline is steady, so only its zoomed-out square is drawn again.
        let squares =
            self.zoomed_out() && self.view().is_some_and(|view| !view.failures.is_empty());
        if crossings || squares || self.operate.pending.is_some() {
            cx.notify();
        }
    }

    /// Takes the trains' new places. Says whether they differ.
    fn move_trains(&mut self, trains: Vec<TrainView>) -> bool {
        let changed = self.operate.trains != trains;
        self.operate.trains = trains;
        changed
    }

    /// Moves the trains on to `now`. Says whether any moved.
    pub(super) fn tick(&mut self, now: Instant) -> bool {
        let since = self.operate.ticked.replace(now);
        let elapsed = since.map_or(Duration::ZERO, |then| now.saturating_duration_since(then));
        match self.operate.motion.advance(elapsed.as_secs_f64() * 1000.0) {
            Some(trains) => self.move_trains(trains),
            None => false,
        }
    }

    /// Whether a train is sliding where it can be seen, which is what frames are asked for.
    pub(super) fn trains_moving(&self) -> bool {
        let visible = self.camera.visible_cells(self.viewport());
        self.operate
            .motion
            .moving(|seg| visible.contains(seg.gx, seg.gy))
    }

    pub(super) fn await_arrival(&mut self, cx: &mut Context<Self>) {
        self.operate.arrival = self.operate.motion.next_due_ms().map(|ms| {
            // why: a millisecond over, so rounding cannot leave the update just short of due.
            let wait = Duration::from_secs_f64((ms + 1.0) / 1000.0);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                // why: fails only once the map has gone.
                let _ = this.update(cx, |this, cx| {
                    let moved = this.tick(cx.background_executor().now());
                    if moved || this.trains_moving() {
                        cx.notify();
                    } else {
                        this.await_arrival(cx);
                    }
                });
            })
        });
    }
}
