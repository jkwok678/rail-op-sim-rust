//! A scripted player.
//!
//! why: so a long session on a real railway can be played without anyone at the
//! controls. It gives only the commands a player has, and decides from the
//! state, which it never writes.

use indexmap::{IndexMap, IndexSet};
use rail_core::min_heap::MinHeap;
use rail_core::timetable::{Action, Cell, SimTime, repeat_offset};
use rail_core::track::{TrackKind, opposite_link};

use crate::calling_on::calling_on_matches;
use crate::engine::Engine;
use crate::failures::has_failed;
use crate::graph::{
    NodeId, RailGraph, Seg, ends_at_buffers, is_facing_signal, leaves_map, node_at, path_of,
    seg_length, step_from,
};
use crate::occupancy::{holder_of, lies_against, next_seg, paths_from, train_keys};
use crate::routes::is_junction;
use crate::service_index::{ServiceIndex, index_services};
use crate::timetable::is_command;
use crate::trains::is_wrecked;
use crate::types::{
    RouteKind, RunStatus, SignallerOrder, SimCommand, Train, TrainControl, TrainId, TrainStatus,
    WaitReason,
};

/// why: far enough ahead that a train seldom brakes for a route it could have had.
const LOOK_AHEAD_M: f64 = 3000.0;
/// why: a route held through a long stand would keep other trains out of the junction.
const LEAVES_SOON_S: SimTime = 40.0;
/// why: about what waiting behind another train costs, so an empty platform a little further on is worth it.
const OCCUPIED_COST_M: f64 = 5000.0;
/// why: time to take a train away, and no longer, as the way out may yet clear.
const ENTERS_SOON_S: SimTime = 5.0;
/// why: long enough for a train to run in, and out again if that is all it has to do there.
const KEEP_ENTRY_CLEAR_S: SimTime = 300.0;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Place {
    Location(String),
    Exits(Vec<NodeId>),
}

/// why: what the train still has to reach before it turns round or its day ends.
#[derive(Debug, Default)]
struct Itinerary {
    places: Vec<Place>,
    /// why: where it goes once it has turned round, so it is not sent to a platform it cannot get out of.
    after: Option<Place>,
    joins: bool,
}

const fn turned(seg: Seg) -> Seg {
    Seg {
        node: seg.node,
        entry: seg.exit,
        exit: seg.entry,
    }
}

fn prefers(graph: &RailGraph, seg: Seg) -> bool {
    let mut preferred = graph[seg.node].preferred.iter();
    preferred.any(|p| p.entry == seg.entry && p.exit == seg.exit)
}

fn is_at(graph: &RailGraph, seg: Seg, place: &Place) -> bool {
    match place {
        Place::Exits(exits) => exits.contains(&seg.node) && leaves_map(graph, seg),
        Place::Location(name) => graph[seg.node].location.as_ref() == Some(name),
    }
}

fn onward(graph: &RailGraph, seg: Seg) -> impl Iterator<Item = Seg> {
    let step = step_from(graph, seg.node, seg.exit);
    step.into_iter()
        .flat_map(|step| paths_from(graph, step.node, step.entry).map(move |path| (step, path)))
        .map(|(step, path)| Seg {
            node: step.node,
            entry: path.entry,
            exit: path.exit,
        })
        .filter(|&next| prefers(graph, next))
}

fn signal_after(graph: &RailGraph, seg: Seg) -> Seg {
    let signal = onward(graph, seg).find(|&next| is_facing_signal(graph, next));
    signal.unwrap_or(seg)
}

fn is_end_of_section(graph: &RailGraph, seg: Seg) -> bool {
    leaves_map(graph, seg)
        || ends_at_buffers(graph, seg)
        || onward(graph, seg).any(|next| is_facing_signal(graph, next))
}

fn follow_on(action: &Action) -> Option<&str> {
    match action {
        Action::FinishNewService(finish) => Some(&finish.next_ref),
        Action::FinishToShuttle(finish) => Some(&finish.next_ref),
        Action::FinishShuttleNewService(finish) => Some(&finish.next_ref),
        _ => None,
    }
}

fn place_of(graph: &RailGraph, action: &Action) -> Option<Place> {
    match action {
        Action::Stop(stop) => Some(Place::Location(stop.location.clone())),
        Action::Pass(pass) => Some(Place::Location(pass.location.clone())),
        Action::FinishExit(finish) => {
            let exits = finish.exits.iter();
            Some(Place::Exits(
                exits.filter_map(|&cell| node_at(graph, cell)).collect(),
            ))
        }
        _ => None,
    }
}

/// The track a train that comes in here will run over before any signal
/// protects it. Empty for a service that starts inside the railway.
fn track_inside(engine: &Engine, rear: Cell) -> Vec<Seg> {
    let (graph, state) = (engine.graph(), engine.state());
    let mut inside = Vec::new();
    let entry = node_at(graph, rear).map(|id| &graph[id]);
    let Some((entry, dead_end)) = entry
        .filter(|node| node.kind == TrackKind::Exit)
        .and_then(|node| Some((node, node.dead_end?)))
    else {
        return inside;
    };
    let mut at = Some(Seg {
        node: entry.id,
        entry: dead_end,
        exit: opposite_link(dead_end),
    });
    while let Some(seg) = at.filter(|&seg| !is_facing_signal(graph, seg)) {
        inside.push(seg);
        at = next_seg(graph, &state.lies, seg);
    }
    inside
}

fn is_routed(engine: &Engine, signal: Seg) -> bool {
    let mut held = engine.state().routes.iter().flat_map(|route| &route.segs);
    held.any(|&seg| seg == signal)
}

fn is_empty_to_next_signal(engine: &Engine, signal: Seg) -> bool {
    let (graph, state) = (engine.graph(), engine.state());
    let held = train_keys(graph, &state.trains);
    let mut seg = signal;
    loop {
        if holder_of(graph, &held, seg).is_some() {
            return false;
        }
        match next_seg(graph, &state.lies, seg) {
            Some(next) if !is_facing_signal(graph, next) => seg = next,
            _ => return true,
        }
    }
}

/// why: `None` while the way ahead is already set, the next signal is too far off to matter, or it is one that a train in front will come to first.
fn next_red_signal(engine: &Engine, train: &Train) -> Option<Seg> {
    let (graph, state) = (engine.graph(), engine.state());
    let others = state.trains.iter().filter(|other| other.id != train.id);
    let held = train_keys(graph, others);
    let mut seg = *train.segs.last()?;
    let mut metres = 0.0;
    while metres < LOOK_AHEAD_M {
        seg = next_seg(graph, &state.lies, seg)?;
        if holder_of(graph, &held, seg).is_some() {
            return None;
        }
        if is_facing_signal(graph, seg) && !is_routed(engine, seg) {
            return Some(seg);
        }
        metres += seg_length(graph, seg);
    }
    None
}

#[derive(Debug, Default)]
pub(super) struct Tally {
    pub messages: usize,
    pub routes: usize,
    pub trains_repaired: usize,
    pub signals_passed: usize,
    pub called_on: usize,
    pub trains_removed: usize,
}

pub(super) struct Signaller {
    services: ServiceIndex,
    reachable: IndexMap<(Seg, Place), bool>,
    /// Every command, in order.
    pub given: Vec<SimCommand>,
    pub tally: Tally,
}

impl Signaller {
    pub fn new(engine: &Engine) -> Self {
        Self {
            services: index_services(engine.timetable()),
            reachable: IndexMap::new(),
            given: Vec::new(),
            tally: Tally::default(),
        }
    }

    fn command(&mut self, engine: &mut Engine, command: SimCommand) -> bool {
        self.given.push(command.clone());
        engine.handle(command).ok
    }

    fn read_messages(&mut self, engine: &mut Engine) {
        let open: Vec<i64> = engine.state().messages.iter().map(|m| m.id).collect();
        for id in open {
            self.command(engine, SimCommand::Acknowledge { id });
            self.tally.messages += 1;
        }
    }

    /// why: a command can bring up a message, which refuses the ones after it until it is read.
    pub fn work(&mut self, engine: &mut Engine) {
        self.read_messages(engine);
        for id in engine.state().trains.ids() {
            if is_wrecked(&engine.state().trains[id]) {
                continue;
            }
            if !self.drive_by_hand(engine, id) {
                self.clear_the_way(engine, id);
            }
            self.read_messages(engine);
        }
        self.clear_entrances(engine);
    }

    /// why: a train comes in on time whatever stands beyond its first cells, as in
    /// RailOS, and with no signal in between it runs into the back of one that a
    /// failure has trapped there.
    fn clear_entrances(&mut self, engine: &mut Engine) {
        let held = train_keys(engine.graph(), &engine.state().trains);
        for inside in self.entries_within(engine, ENTERS_SOON_S) {
            let graph = engine.graph();
            let id = inside.iter().find_map(|&seg| holder_of(graph, &held, seg));
            let trapped = id.and_then(|id| engine.state().trains.find(id));
            let Some(trapped) = trapped.filter(|train| train.speed <= 0.0) else {
                continue;
            };
            let train_id = trapped.id;
            if trapped.control == TrainControl::Timetable {
                self.command(engine, SimCommand::TakeControl { train_id });
            }
            if self.command(engine, SimCommand::RemoveTrain { train_id }) {
                self.tally.trains_removed += 1;
            }
        }
    }

    /// why: the track each train due in that soon will run over before any signal protects it.
    fn entries_within(&self, engine: &Engine, seconds: SimTime) -> Vec<Vec<Seg>> {
        let state = engine.state();
        let pending = state.runs.iter().filter(|r| r.status == RunStatus::Pending);
        pending
            .filter_map(|run| {
                let service = self.services.get(&run.service)?;
                let Some(Action::StartNew(start)) = service.actions.first() else {
                    return None;
                };
                let due = start.time + repeat_offset(service, run.repeat);
                (due - state.time <= seconds).then(|| track_inside(engine, start.rear))
            })
            .collect()
    }

    /// why: true while the train is in the signaller's hands and needs no route yet.
    fn drive_by_hand(&mut self, engine: &mut Engine, train_id: TrainId) -> bool {
        let train = &engine.state().trains[train_id];
        if train.failed && train.control == TrainControl::Timetable {
            self.command(engine, SimCommand::TakeControl { train_id });
        }
        let train = &engine.state().trains[train_id];
        let TrainControl::Signaller {
            order,
            allowed_red_signal_node: allowed_red,
            ..
        } = train.control
        else {
            return self.pass_failed_signal(engine, train_id);
        };
        if train.working.done {
            return true;
        }
        if train.speed > 0.0 {
            if allowed_red.is_none() && order != SignallerOrder::Stop {
                self.command(engine, SimCommand::Stop { train_id });
            }
            return true;
        }
        if train.failed {
            if self.command(engine, SimCommand::RepairTrain { train_id }) {
                self.tally.trains_repaired += 1;
            }
        } else if allowed_red.is_some() {
            return true;
        }
        self.command(engine, SimCommand::RestoreTimetable { train_id });
        true
    }

    /// why: a failed signal stays red for up to three hours, and RailOS says trains can only pass it under signaller control.
    fn pass_failed_signal(&mut self, engine: &mut Engine, train_id: TrainId) -> bool {
        let (graph, state) = (engine.graph(), engine.state());
        let train = &state.trains[train_id];
        let front = train.segs.last();
        let signal = front.and_then(|&front| next_seg(graph, &state.lies, front));
        let held_at_failed = train.status == TrainStatus::Waiting
            && train.wait == Some(WaitReason::Signal)
            && signal.is_some_and(|signal| {
                has_failed(state, signal.node)
                    && is_routed(engine, signal)
                    && is_empty_to_next_signal(engine, signal)
            });
        if !held_at_failed {
            return false;
        }
        self.command(engine, SimCommand::TakeControl { train_id });
        if self.command(engine, SimCommand::PassRed { train_id }) {
            self.tally.signals_passed += 1;
        }
        true
    }

    fn clear_the_way(&mut self, engine: &mut Engine, id: TrainId) {
        let train = &engine.state().trains[id];
        let runs_itself = train.control == TrainControl::Timetable && !train.working.done;
        if !runs_itself || engine.state().pending.is_some() || !self.leaves_soon(engine, train) {
            return;
        }
        let Some(signal) = next_red_signal(engine, train) else {
            return;
        };
        let itinerary = self.itinerary(engine, train);
        let joins = itinerary.joins;
        let Some(way) = self.search(engine, signal, &itinerary) else {
            return;
        };
        if joins && self.may_call_on(engine, id) {
            let at = engine.graph()[signal.node].cell;
            if self.command(engine, SimCommand::CallOn { at }) {
                self.tally.called_on += 1;
            }
            return;
        }
        self.set_route_along(engine, &way);
    }

    fn may_call_on(&self, engine: &Engine, id: TrainId) -> bool {
        let (graph, state) = (engine.graph(), engine.state());
        calling_on_matches(graph, state, &self.services).contains_key(&id)
    }

    fn leaves_soon(&self, engine: &Engine, train: &Train) -> bool {
        if train.status != TrainStatus::Dwelling {
            return true;
        }
        let working = &train.working;
        let action = self.actions_of(train).get(working.index);
        if action.is_none_or(is_command) {
            return false;
        }
        let time = engine.state().time;
        working
            .release_at
            .is_none_or(|release_at| release_at - time < LEAVES_SOON_S)
    }

    fn actions_of(&self, train: &Train) -> &[Action] {
        let service = self.services.get(&train.working.service);
        service.map_or(&[], |service| &service.actions)
    }

    fn itinerary(&self, engine: &Engine, train: &Train) -> Itinerary {
        let mut itinerary = Itinerary::default();
        let mut turned_round = false;
        for action in self.actions_ahead(train) {
            match action {
                Action::FinishJoin(_) => {
                    itinerary.joins = true;
                    break;
                }
                Action::ChangeDirection(_) => turned_round = !turned_round,
                _ => {}
            }
            let Some(place) = place_of(engine.graph(), action) else {
                continue;
            };
            if turned_round {
                itinerary.after = Some(place);
                break;
            }
            let here =
                matches!(&place, Place::Location(name) if train.working.at.as_ref() == Some(name));
            if !here {
                itinerary.places.push(place);
            }
        }
        itinerary
    }

    /// why: through into the service the train becomes, as that decides which platform is any use to it.
    fn actions_ahead(&self, train: &Train) -> impl Iterator<Item = &Action> {
        let ahead = self.actions_of(train).iter().skip(train.working.index);
        let next = ahead.clone().next_back().and_then(follow_on);
        let next = next.and_then(|reference| self.services.get(reference));
        ahead.chain(
            next.into_iter()
                .flat_map(|next| next.actions.iter().skip(1)),
        )
    }

    /// The way from the red signal to where the train next stops for good.
    fn search(&mut self, engine: &Engine, start: Seg, itinerary: &Itinerary) -> Option<Vec<Seg>> {
        struct Reached {
            seg: Seg,
            places: usize,
            metres: f64,
            from: Option<usize>,
        }
        let Itinerary {
            places,
            after,
            joins,
        } = itinerary;
        if places.is_empty() {
            return None;
        }
        let (graph, state) = (engine.graph(), engine.state());
        let held = train_keys(graph, &state.trains);
        let entries = self.entries_within(engine, KEEP_ENTRY_CLEAR_S);
        let expected: IndexSet<NodeId> = entries.iter().flatten().map(|seg| seg.node).collect();
        let reach = |seg: Seg, from: Option<(usize, &Reached)>| {
            if expected.contains(&seg.node)
                || (has_failed(state, seg.node) && lies_against(graph, &state.lies, seg))
            {
                return None;
            }
            let (mut reached, so_far) = from.map_or((0, 0.0), |(_, at)| (at.places, at.metres));
            if places
                .get(reached)
                .is_some_and(|place| is_at(graph, seg, place))
            {
                reached += 1;
            }
            let in_the_way = !joins && holder_of(graph, &held, seg).is_some();
            let diverges = path_of(graph, seg).is_some_and(|path| path.rail.0 > 0);
            let metres = so_far
                + seg_length(graph, seg).max(1.0)
                + if in_the_way { OCCUPIED_COST_M } else { 0.0 }
                + if diverges { 1.0 } else { 0.0 };
            Some(Reached {
                seg,
                places: reached,
                metres,
                from: from.map(|(at, _)| at),
            })
        };
        let mut steps: Vec<Reached> = Vec::new();
        let mut queue = MinHeap::new(|a: &(f64, usize), b: &(f64, usize)| a.0 < b.0);
        let mut settled: IndexSet<(Seg, usize)> = IndexSet::new();
        if let Some(first) = reach(start, None) {
            queue.push((first.metres, 0));
            steps.push(first);
        }
        while let Some((_, at)) = queue.pop() {
            let Reached {
                seg,
                places: reached,
                ..
            } = steps[at];
            if !settled.insert((seg, reached)) {
                continue;
            }
            let gets_out = |signaller: &mut Self| {
                let mut after = after.iter();
                after.all(|after| signaller.can_reach(graph, turned(seg), after))
            };
            if reached == places.len() && is_end_of_section(graph, seg) && gets_out(self) {
                let back = |&at: &usize| steps[at].from;
                let mut way: Vec<Seg> = std::iter::successors(Some(at), back)
                    .map(|at| steps[at].seg)
                    .collect();
                way.reverse();
                return Some(way);
            }
            for next in onward(graph, seg) {
                if let Some(next) = reach(next, Some((at, &steps[at]))) {
                    queue.push((next.metres, steps.len()));
                    steps.push(next);
                }
            }
        }
        None
    }

    /// why: asked of the track alone, so each answer holds for the whole session.
    fn can_reach(&mut self, graph: &RailGraph, from: Seg, place: &Place) -> bool {
        let key = (from, place.clone());
        if let Some(&known) = self.reachable.get(&key) {
            return known;
        }
        let mut seen = IndexSet::new();
        let mut open = vec![from];
        let mut found = false;
        while let Some(seg) = open.pop().filter(|_| !found) {
            if seen.insert(seg) {
                found = seen.len() > 1 && is_at(graph, seg, place);
                open.extend(onward(graph, seg));
            }
        }
        self.reachable.insert(key, found);
        found
    }

    /// why: a train waiting on a single line meets the next one coming the other
    /// way and neither can move, so the route goes on to where it can be passed.
    fn set_route_along(&mut self, engine: &mut Engine, way: &[Seg]) {
        let graph = engine.graph();
        let goes_on_past = |seg: Seg, next: Seg| {
            let faces_traffic = [seg, next].iter().all(|&s| prefers(graph, turned(s)));
            !is_facing_signal(graph, next) || (faces_traffic && !is_routed(engine, next))
        };
        let end = way
            .windows(2)
            .position(|pair| !goes_on_past(pair[0], pair[1]))
            .unwrap_or(way.len() - 1);
        let beyond = way.get(end + 1).copied();
        let beyond = beyond.unwrap_or_else(|| signal_after(graph, way[end]));
        let via: IndexSet<NodeId> = way[1..=end]
            .iter()
            .map(|seg| seg.node)
            .filter(|&node| node != beyond.node && is_junction(&graph[node]))
            .collect();
        let set = SimCommand::SetRoute {
            from: graph[way[0].node].cell,
            to: graph[beyond.node].cell,
            kind: RouteKind::Preferred,
            via: via.iter().map(|&node| graph[node].cell).collect(),
        };
        if self.command(engine, set) {
            self.tally.routes += 1;
        }
    }
}
