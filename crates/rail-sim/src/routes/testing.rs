//! A bench on a drawn railway, to set routes on by cell.

use rail_core::map::RailMap;
use rail_core::timetable::Cell;

use super::{set_route, toggle_points};
use crate::context::testing::{Bench, empty_state, train};
use crate::crossings::initial_crossings;
use crate::fixtures::cell;
use crate::graph::{NodeId, PerNode, Seg, build_graph, node_at};
use crate::occupancy::next_seg;
use crate::route_cancel::cancel_route;
use crate::types::{CommandResult, RouteKind, TrainId};

impl Bench {
    pub fn on(map: &RailMap) -> Self {
        let mut bench = Self::new("-");
        bench.graph = build_graph(map);
        bench.state = empty_state(&bench.graph);
        bench.state.crossings = initial_crossings(&bench.graph);
        let lies = bench.graph.nodes.0.iter().map(|node| node.default_lie);
        bench.state.lies = PerNode(lies.collect());
        bench
    }

    pub fn node(&self, at: Cell) -> NodeId {
        node_at(&self.graph, at).unwrap()
    }

    pub fn route(&mut self, from: Cell, to: Cell, kind: RouteKind, via: &[Cell]) -> CommandResult {
        set_route(&mut self.ctx(), from, to, kind, via)
    }

    /// Sets a route along the bottom row, which must be allowed.
    pub fn set(&mut self, from: i32, to: i32, kind: RouteKind) {
        let result = self.route(cell(from, 0), cell(to, 0), kind, &[]);
        assert_eq!(result, CommandResult::done());
    }

    pub fn cancel(&mut self, at: Cell, lock: bool) -> CommandResult {
        cancel_route(&self.graph, &mut self.state, &mut self.log, at, lock)
    }

    pub fn toggle(&mut self, at: Cell) -> CommandResult {
        toggle_points(&mut self.ctx(), at)
    }

    /// Stands a train on two cells side by side, the front on the second.
    pub fn put_train(&mut self, rear: Cell, front: Cell) -> TrainId {
        let (rear, front) = (self.node(rear), self.node(front));
        let paths = self.graph[rear].paths.iter();
        let segs = paths
            .map(|path| Seg {
                node: rear,
                entry: path.entry,
                exit: path.exit,
            })
            .find_map(|seg| {
                let next = next_seg(&self.graph, &self.state.lies, seg)?;
                (next.node == front).then(|| vec![seg, next])
            })
            .unwrap();
        let id = TrainId(self.state.next_train_id);
        self.state.next_train_id += 1;
        let mut train = train(id.0);
        train.segs = segs;
        self.state.trains.push(train);
        id
    }

    /// The cells of each route, in order.
    pub fn route_cells(&self) -> Vec<Vec<(i32, i32)>> {
        let cell_of = |seg: &Seg| {
            let Cell { gx, gy } = self.graph[seg.node].cell;
            (gx, gy)
        };
        let routes = self.state.routes.iter();
        routes
            .map(|route| route.segs.iter().map(cell_of).collect())
            .collect()
    }

    /// As `route_cells`, for a railway of one row.
    pub fn route_gxs(&self) -> Vec<Vec<i32>> {
        let routes = self.route_cells().into_iter();
        routes
            .map(|cells| cells.into_iter().map(|(gx, _)| gx).collect())
            .collect()
    }
}
