//! Slides the trains between the engine's updates, which come about ten a second.

use std::{collections::VecDeque, sync::Arc};

use rail_core::map::connectivity::link_offset;
use rail_sim::view_types::{SimView, TrainView, ViewSeg};

/// why: enough to ride out updates that arrive unevenly. A longer queue would leave the trains drawn ever further behind.
const MAX_WAITING: usize = 3;

/// A train's way from where one update has it to where the next does.
#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    rails: Vec<ViewSeg>,
    from: Ends,
    to: Ends,
}

impl Slide {
    /// Every rail the train touches on the way.
    pub fn rails(&self) -> &[ViewSeg] {
        &self.rails
    }

    /// The train's segments this far along the way, from 0 to 1.
    pub fn at(&self, fraction: f64) -> Vec<ViewSeg> {
        let mix = |a: f64, b: f64| a + (b - a) * fraction;
        let rear = mix(self.from.rear, self.to.rear);
        let front = mix(self.from.front, self.to.front);
        (0u32..)
            .zip(&self.rails)
            .filter_map(|(i, rail)| {
                let i = f64::from(i);
                let seg = ViewSeg {
                    from: (rear - i).max(0.0),
                    to: (front - i).min(1.0),
                    ..*rail
                };
                (seg.to > seg.from).then_some(seg)
            })
            .collect()
    }
}

/// why: measured in cells along the joined rails, so a train keeps its length as it slides.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ends {
    rear: f64,
    front: f64,
}

fn ends_of(segs: &[ViewSeg], start: usize) -> Ends {
    // why: no train is anywhere near four billion cells long.
    let count = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    Ends {
        rear: count(start) + segs.first().map_or(0.0, |seg| seg.from),
        front: count(start + segs.len().saturating_sub(1)) + segs.last().map_or(0.0, |seg| seg.to),
    }
}

fn same_rail(a: &ViewSeg, b: &ViewSeg) -> bool {
    a.gx == b.gx && a.gy == b.gy && a.entry == b.entry && a.exit == b.exit
}

fn leads_into(a: &ViewSeg, b: &ViewSeg) -> bool {
    let (Some((out_x, out_y)), Some((back_x, back_y))) =
        (link_offset(a.exit), link_offset(b.entry))
    else {
        return false;
    };
    a.gx + out_x == b.gx && a.gy + out_y == b.gy && b.gx + back_x == a.gx && b.gy + back_y == a.gy
}

/// why: `None` when the two do not follow on from each other, as after a reversal.
fn join_rails(from: &[ViewSeg], to: &[ViewSeg]) -> Option<(Vec<ViewSeg>, usize)> {
    let first = to.first()?;
    let last = from.last()?;
    let Some(shared) = from.iter().position(|seg| same_rail(seg, first)) else {
        return leads_into(last, first).then(|| ([from, to].concat(), from.len()));
    };
    let overlap = from.get(shared..).unwrap_or_default();
    let agrees = overlap.iter().zip(to).all(|(a, b)| same_rail(a, b));
    agrees.then(|| {
        let rest = to.get(overlap.len()..).unwrap_or_default();
        ([from, rest].concat(), shared)
    })
}

/// why: `None` when there is nothing to slide, because the train stands still or has to jump.
pub fn slide_between(from: &[ViewSeg], to: &[ViewSeg]) -> Option<Slide> {
    let (rails, to_start) = join_rails(from, to)?;
    let start = ends_of(from, 0);
    let end = ends_of(to, to_start);
    (start != end).then_some(Slide {
        rails,
        from: start,
        to: end,
    })
}

/// why: updates arrive about ten times a second, but not evenly, and each covers
/// a whole number of engine steps. Playing them back by the session's own clock,
/// slightly late, keeps a steady train steady. When the queue runs dry the
/// clock waits, which leaves it exactly as late as it needs to be.
#[derive(Debug, Default)]
pub struct TrainMotion {
    current: Option<Arc<SimView>>,
    waiting: VecDeque<Arc<SimView>>,
    clock: f64,
    /// One for each train of `current`, in its order.
    slides: Vec<Option<Slide>>,
}

impl TrainMotion {
    /// Takes the next update. `None` when what is already drawn is still right.
    pub fn show(&mut self, view: Option<Arc<SimView>>) -> Option<Vec<TrainView>> {
        let newest = self.waiting.back().or(self.current.as_ref());
        let (Some(view), Some(newest)) = (view.clone(), newest) else {
            return Some(self.restart(view));
        };
        if view.time < newest.time {
            return Some(self.restart(Some(view)));
        }
        if view.time == newest.time {
            // why: a command changed something without the clock moving, so this replaces the update it followed.
            if self.waiting.pop_back().is_none() {
                return Some(self.restart(Some(view)));
            }
        }
        self.waiting.push_back(view);
        let late = self.waiting.len() > MAX_WAITING;
        if late && let Some(oldest) = self.waiting.front().cloned() {
            self.arrive(oldest);
        }
        self.aim();
        late.then(|| self.positions())
    }

    /// Moves on by this much real time. `None` when nothing drawn has moved.
    pub fn advance(&mut self, ms: f64) -> Option<Vec<TrainView>> {
        let speed = self.waiting.front()?.speed;
        self.clock += ms / 1000.0 * speed;
        let mut arrived = false;
        while let Some(view) = self.waiting.front() {
            if view.time > self.clock {
                break;
            }
            let view = view.clone();
            self.arrive(view);
            arrived = true;
        }
        if self.waiting.is_empty() {
            self.clock = self.current.as_ref().map_or(0.0, |view| view.time);
        }
        if arrived {
            self.aim();
        }
        let moving = arrived || self.slides.iter().any(Option::is_some);
        moving.then(|| self.positions())
    }

    /// Whether some train is on its way over rail that `seen` accepts.
    pub fn moving(&self, seen: impl Fn(&ViewSeg) -> bool) -> bool {
        !self.waiting.is_empty()
            && self
                .slides
                .iter()
                .flatten()
                .any(|slide| slide.rails().iter().any(&seen))
    }

    /// The real time until the next update is due, when one is waiting.
    pub fn next_due_ms(&self) -> Option<f64> {
        let next = self.waiting.front()?;
        (next.speed > 0.0).then(|| ((next.time - self.clock) / next.speed * 1000.0).max(0.0))
    }

    fn aim(&mut self) {
        let next = self.waiting.front();
        let trains = self.current.as_ref().map(|view| view.trains.as_slice());
        self.slides = trains
            .unwrap_or_default()
            .iter()
            .map(|train| {
                let ahead = next?.trains.iter().find(|t| t.id == train.id)?;
                slide_between(&train.segs, &ahead.segs)
            })
            .collect();
    }

    fn positions(&self) -> Vec<TrainView> {
        let Some(current) = &self.current else {
            return Vec::new();
        };
        let fraction = self.waiting.front().map_or(0.0, |next| {
            (self.clock - current.time) / (next.time - current.time)
        });
        current
            .trains
            .iter()
            .zip(&self.slides)
            .map(|(train, slide)| match slide {
                Some(slide) => TrainView {
                    segs: slide.at(fraction),
                    ..train.clone()
                },
                None => train.clone(),
            })
            .collect()
    }

    fn arrive(&mut self, view: Arc<SimView>) {
        self.clock = self.clock.max(view.time);
        self.current = Some(view);
        self.waiting.pop_front();
    }

    fn restart(&mut self, view: Option<Arc<SimView>>) -> Vec<TrainView> {
        self.clock = view.as_ref().map_or(0.0, |view| view.time);
        self.current = view;
        self.waiting.clear();
        self.aim();
        self.positions()
    }
}

#[cfg(test)]
mod tests;
