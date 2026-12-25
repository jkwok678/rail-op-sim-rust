//! One train becoming two.

use rail_core::js;
use rail_core::timetable::{Action, Service, Split, TrainSpec};

use super::places::{flip, named, standing_at};
use super::shuttles::mark_taken_over;
use super::working::{MIN_ACTION_GAP, action_due, first_report, linked_headcode, warning_mark};
use crate::context::RunnerContext;
use crate::graph::{RailGraph, Seg, seg_length};
use crate::occupancy::{lies_against, next_seg};
use crate::reminders::mark_of;
use crate::routes::release_under;
use crate::trains::{segs_occupied, train_from_spec};
use crate::types::{Train, TrainId, TrainStatus, TrainWorking};

/// The end the new train comes off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SplitSide {
    Front,
    Rear,
}

#[derive(Debug, Clone, Copy)]
struct Walked {
    seg: Seg,
    /// why: the points lie against the train, so a portion stood here would derail.
    derail: bool,
}

/// The segment one cell ahead, facing the way `from` does.
fn walk_ahead(ctx: &RunnerContext<'_>, from: Seg) -> Option<Walked> {
    let seg = next_seg(ctx.graph, &ctx.state.lies, from)?;
    Some(Walked {
        seg,
        derail: lies_against(ctx.graph, &ctx.state.lies, seg),
    })
}

/// The segment one cell behind, still facing the way the train does.
fn walk_back(ctx: &RunnerContext<'_>, from: Seg) -> Option<Walked> {
    let Walked { seg, derail } = walk_ahead(ctx, flip(from))?;
    Some(Walked {
        seg: flip(seg),
        derail,
    })
}

/// why: the working's stop wins, then the front cell, then the rear, so a split
/// is still named when the stop label is missing.
fn split_location(graph: &RailGraph, train: &Train) -> Option<String> {
    let name_of = |seg: Option<&Seg>| named(graph[seg?.node].location.as_ref());
    named(train.working.at.as_ref())
        .or_else(|| name_of(train.segs.last()))
        .or_else(|| name_of(train.segs.first()))
        .map(str::to_owned)
}

#[derive(Debug, Clone, Copy)]
struct SplitEnds {
    rear: [Seg; 2],
    front: [Seg; 2],
    /// why: cells the original train does not already occupy. They must be clear or the portion has nowhere to stand.
    check: [Walked; 2],
}

/// How many cells there are one way, and how many of them reach to the last with the location's name.
#[derive(Debug, Clone, Copy)]
struct Reach {
    count: u8,
    named: u8,
}

impl Reach {
    fn of(
        first: Option<Walked>,
        second: Option<Walked>,
        is_named: impl Fn(Walked) -> bool,
        base: Self,
    ) -> Self {
        let Some(first) = first else { return base };
        let mut reach = Self {
            count: base.count + 1,
            named: if is_named(first) {
                base.count + 1
            } else {
                base.named
            },
        };
        if let Some(second) = second {
            reach.count = base.count + 2;
            if is_named(second) {
                reach.named = base.count + 2;
            }
        }
        reach
    }
}

struct SplitWalks {
    mid: Seg,
    lead: Seg,
    ahead: [Option<Walked>; 2],
    behind: [Option<Walked>; 2],
    ahead_reach: Reach,
    /// Counts the rear cell of the train itself.
    behind_reach: Reach,
}

impl SplitWalks {
    fn two_ahead(&self) -> Option<SplitEnds> {
        let [Some(first), Some(second)] = self.ahead else {
            return None;
        };
        Some(SplitEnds {
            rear: [self.mid, self.lead],
            front: [first.seg, second.seg],
            check: [first, second],
        })
    }

    fn one_each_way(&self) -> Option<SplitEnds> {
        let ([Some(ahead), _], [Some(behind), _]) = (self.ahead, self.behind) else {
            return None;
        };
        Some(SplitEnds {
            rear: [behind.seg, self.mid],
            front: [self.lead, ahead.seg],
            check: [ahead, behind],
        })
    }

    fn two_behind(&self) -> Option<SplitEnds> {
        let [Some(first), Some(second)] = self.behind else {
            return None;
        };
        Some(SplitEnds {
            rear: [second.seg, first.seg],
            front: [self.mid, self.lead],
            check: [first, second],
        })
    }

    /// why: RailOS tries two cells ahead, then one each way, then two behind, and
    /// only then lets the front overhang the name. The first arrangement that fits wins.
    fn choose(&self) -> Option<SplitEnds> {
        let (ahead, behind) = (self.ahead_reach, self.behind_reach);
        let room_behind = behind.named >= 1 && behind.count >= 2;
        let fits = |fits: bool, ends: Option<SplitEnds>| ends.filter(|_| fits);
        fits(ahead.named == 2, self.two_ahead())
            .or_else(|| fits(ahead.named == 1 && room_behind, self.one_each_way()))
            .or_else(|| fits(behind.named >= 2 && behind.count == 3, self.two_behind()))
            .or_else(|| fits(ahead.named == 1 && ahead.count == 2, self.two_ahead()))
            .or_else(|| fits(ahead.count >= 1 && room_behind, self.one_each_way()))
    }
}

enum CannotSplit {
    Short,
    Points,
    Train,
}

fn split_ends(
    ctx: &RunnerContext<'_>,
    train: TrainId,
    location: &str,
) -> Result<SplitEnds, CannotSplit> {
    let &[mid, .., lead] = ctx.state.trains[train].segs.as_slice() else {
        return Err(CannotSplit::Short);
    };
    let ahead = walk_ahead(ctx, lead);
    let ahead = [ahead, ahead.and_then(|w| walk_ahead(ctx, w.seg))];
    let behind = walk_back(ctx, mid);
    let behind = [behind, behind.and_then(|w| walk_back(ctx, w.seg))];
    let is_named = |seg: Seg| ctx.graph[seg.node].location.as_deref() == Some(location);
    let reach = |[first, second]: [Option<Walked>; 2], base: Reach| {
        Reach::of(first, second, |w| is_named(w.seg), base)
    };
    let walks = SplitWalks {
        mid,
        lead,
        ahead,
        behind,
        ahead_reach: reach(ahead, Reach { count: 0, named: 0 }),
        behind_reach: reach(
            behind,
            Reach {
                count: 1,
                named: u8::from(is_named(mid)),
            },
        ),
    };
    let chosen = walks.choose().ok_or(CannotSplit::Short)?;
    if chosen.check.iter().any(|w| w.derail) {
        return Err(CannotSplit::Points);
    }
    let needed = chosen.check.map(|w| w.seg);
    if segs_occupied(ctx.graph, &ctx.state.trains, &needed, Some(train)) {
        return Err(CannotSplit::Train);
    }
    Ok(chosen)
}

fn place_portion(graph: &RailGraph, train: &mut Train, [rear, front]: [Seg; 2]) {
    train.segs = vec![rear, front];
    train.front_m = seg_length(graph, front);
    train.speed = 0.0;
    train.status = TrainStatus::Dwelling;
    train.wait = None;
}

fn report_too_short(ctx: &mut RunnerContext<'_>, train: TrainId, at: &str) {
    if first_report(ctx, train) {
        let headcode = &ctx.state.trains[train].headcode;
        let text = format!("{headcode} failed to split - location too short at {at}");
        ctx.log.error_on_screen(ctx.state.time, text);
    }
}

fn report_obstructed(ctx: &mut RunnerContext<'_>, train: TrainId, why: &str, at: &str) {
    // why: stamping the action time now makes the next attempt wait out the action gap.
    ctx.state.trains[train].working.last_action_at = ctx.state.time;
    if first_report(ctx, train) {
        let headcode = &ctx.state.trains[train].headcode;
        let text = format!("{headcode} unable to split - {why} at {at}");
        ctx.log.warning_on_screen(ctx.state.time, text);
    }
}

pub(super) fn split_train(
    ctx: &mut RunnerContext<'_>,
    id: TrainId,
    split: &Split,
    side: SplitSide,
) -> bool {
    if !action_due(ctx, id, split.time) {
        return false;
    }
    let train = &ctx.state.trains[id];
    let Some(at) = split_location(ctx.graph, train) else {
        let at = standing_at(ctx.graph, train);
        report_too_short(ctx, id, &at);
        return false;
    };
    let ends = match split_ends(ctx, id, &at) {
        Ok(ends) => ends,
        Err(why) => {
            match why {
                CannotSplit::Short => report_too_short(ctx, id, &at),
                CannotSplit::Points => report_obstructed(ctx, id, "points set wrongly", &at),
                CannotSplit::Train => report_obstructed(ctx, id, "other train obstructing", &at),
            }
            return false;
        }
    };
    let services = ctx.services;
    let Some(service) = services.get(&split.new_ref) else {
        if first_report(ctx, id) {
            let headcode = &ctx.state.trains[id].headcode;
            let text = format!("{headcode} failed to split - no service {}", split.new_ref);
            ctx.log.error(ctx.state.time, text);
        }
        return false;
    };
    divide(ctx, id, split, side, service, ends, &at);
    true
}

/// why: mass and power are shared as the timetable says, or equally. Length
/// goes with the mass. Brake rate and maximum speed are not shared, because
/// neither is a quantity of the train that can be divided.
fn divide(
    ctx: &mut RunnerContext<'_>,
    id: TrainId,
    split: &Split,
    side: SplitSide,
    service: &Service,
    ends: SplitEnds,
    at: &str,
) {
    let graph = ctx.graph;
    let now = ctx.state.time;
    let mass_percent = split.mass_percent.unwrap_or(50.0);
    let power_percent = split.power_percent.unwrap_or(50.0);
    let train = &mut ctx.state.trains[id];
    let share = Share {
        mass_kg: (train.mass_kg * mass_percent) / 100.0,
        power_w: (train.power_w * power_percent) / 100.0,
        length_m: (train.length_m * mass_percent) / 100.0,
    };
    train.mass_kg -= share.mass_kg;
    train.power_w -= share.power_w;
    train.length_m -= share.length_m;

    let mut portion = portion_train(ctx, id, service, share, at);
    let train = &mut ctx.state.trains[id];
    let side = match side {
        SplitSide::Front => {
            train.working.extra_dwell += MIN_ACTION_GAP;
            place_portion(graph, train, ends.rear);
            place_portion(graph, &mut portion, ends.front);
            "front"
        }
        SplitSide::Rear => {
            portion.working.extra_dwell += MIN_ACTION_GAP;
            place_portion(graph, train, ends.front);
            place_portion(graph, &mut portion, ends.rear);
            "rear"
        }
    };
    let (portion_id, other) = (portion.id, portion.headcode.clone());
    ctx.state.trains.push(portion);
    // why: the front portion can stand a cell ahead of where the whole train did.
    for part in [id, portion_id] {
        release_under(ctx.state, part);
    }

    let train = &mut ctx.state.trains[id];
    let text = format!(
        "{} split mass%-Power% = {}-{} from {side} to {other} at {at}",
        train.headcode,
        js::number_to_string(mass_percent),
        js::number_to_string(power_percent),
    );
    let mark = mark_of(train, split.warning == Some(true), false);
    train.working.index += 1;
    train.working.last_action_at = now;
    train.working.release_at = None;
    train.working.held_reported = false;
    train.working.at = Some(at.to_owned());
    ctx.info(text, mark);
    // why: the new train is created by its own first action, so that action's flag decides.
    let warned = service.actions.first().is_some_and(Action::warning);
    ctx.info(format!("{other} created at {at}"), warning_mark(warned));
}

/// What goes with the new train.
#[derive(Debug, Clone, Copy)]
struct Share {
    mass_kg: f64,
    power_w: f64,
    length_m: f64,
}

fn portion_train(
    ctx: &mut RunnerContext<'_>,
    parent: TrainId,
    service: &Service,
    share: Share,
    at: &str,
) -> Train {
    let headcode = linked_headcode(ctx, parent, &service.reference);
    let id = TrainId(ctx.state.next_train_id);
    ctx.state.next_train_id += 1;
    let parent = &ctx.state.trains[parent];
    let repeat = parent.working.repeat;
    let description = service.description.as_ref().unwrap_or(&parent.description);
    let spec = TrainSpec {
        start_speed_kmh: 0.0,
        max_speed_kmh: parent.max_speed * 3.6,
        mass_tonnes: share.mass_kg / 1000.0,
        brake_force_tonnes: 1.0,
        power_kw: share.power_w / 1000.0,
        signaller_speed_kmh: None,
    };
    let working = TrainWorking {
        service: service.reference.clone(),
        repeat,
        index: 1,
        at: Some(at.to_owned()),
        arrived_at: parent.working.arrived_at,
        last_action_at: ctx.state.time,
        release_at: None,
        extra_dwell: 0.0,
        held_reported: false,
        done: false,
    };
    let portion = Train {
        mass_kg: share.mass_kg,
        power_w: share.power_w,
        failed: parent.failed,
        brake_rate: parent.brake_rate,
        max_speed: parent.max_speed,
        signaller_max_speed: parent.signaller_max_speed,
        length_m: share.length_m,
        ..train_from_spec(id, headcode, description, &spec, working)
    };
    mark_taken_over(ctx.state, &service.reference, repeat);
    portion
}
