use rail_core::map::NamedRef;

use super::*;
use crate::fixtures::*;

fn seg(node: u32, entry: u8, exit: u8) -> Seg {
    let node = NodeId(node);
    Seg { node, entry, exit }
}

fn step(node: u32, entry: u8) -> Option<Step> {
    let node = NodeId(node);
    Some(Step { node, entry })
}

#[test]
fn numbers_every_track_and_finds_it_by_cell() {
    let graph = build_graph(&line("X-->X"));
    let gxs: Vec<i32> = graph.nodes.0.iter().map(|n| n.cell.gx).collect();
    assert_eq!(gxs, [0, 1, 2, 3, 4]);
    assert_eq!(node_at(&graph, cell(3, 0)), Some(NodeId(3)));
    assert_eq!(node_at(&graph, cell(9, 0)), None);
}

#[test]
fn numbers_nodes_a_row_at_a_time_whatever_order_they_were_placed_in() {
    let mut map = RailMap::new();
    for (gx, gy) in [(2, 1), (0, 1), (3, 0), (-1, 0), (0, -2)] {
        place(&mut map, gx, gy, TrackKind::Straight, "STRAIGHTH");
    }
    let graph = build_graph(&map);
    let cells: Vec<Cell> = graph.nodes.0.iter().map(|n| n.cell).collect();
    let expected = [(0, -2), (-1, 0), (3, 0), (0, 1), (2, 1)];
    assert_eq!(cells, expected.map(|(gx, gy)| cell(gx, gy)));
}

#[test]
fn steps_between_joined_cells_and_off_the_map_at_an_exit() {
    let graph = build_graph(&line("X--X"));
    assert_eq!(step_from(&graph, NodeId(1), 5), step(2, 3));
    assert_eq!(step_from(&graph, NodeId(1), 3), step(0, 5));
    assert_eq!(graph[NodeId(3)].dead_end, Some(5));
    assert_eq!(step_from(&graph, NodeId(3), 5), None);
    assert!(leaves_map(&graph, seg(3, 3, 5)));
}

#[test]
fn steps_through_paired_linked_track_and_stops_at_unpaired() {
    let through = |paired| {
        let graph = build_graph(&linked_line(paired));
        let mouth = node_at(&graph, cell(4, 0)).unwrap();
        step_from(&graph, mouth, 5).map(|s| (graph[s.node].cell, s.entry))
    };
    assert_eq!(through(true), Some((cell(0, 3), 3)));
    assert_eq!(through(false), None);
}

#[test]
fn gives_a_dead_end_a_path_in_each_direction() {
    let graph = build_graph(&line("[--]"));
    let paths = graph[NodeId(3)].paths.iter().map(|p| (p.entry, p.exit));
    assert_eq!(paths.collect::<Vec<_>>(), [(3, 5), (5, 3)]);
    assert!(ends_at_buffers(&graph, seg(3, 3, 5)));
}

#[test]
fn knows_which_way_a_signal_faces() {
    let graph = build_graph(&line("X><X"));
    assert!(is_facing_signal(&graph, seg(1, 3, 5)));
    assert!(!is_facing_signal(&graph, seg(1, 5, 3)));
    assert!(is_facing_signal(&graph, seg(2, 5, 3)));
    assert_eq!(graph[NodeId(1)].signal_aspects, 4);
    assert_eq!(graph[NodeId(0)].signal_aspects, 0);
}

#[test]
fn indexes_locations_by_name() {
    let mut map = line("X-PP-X");
    name_cells(&mut map, &[2, 3], 0, "Ashfield");
    let graph = build_graph(&map);
    assert_eq!(
        graph.locations.get("Ashfield"),
        Some(&vec![NodeId(2), NodeId(3)])
    );
    assert_eq!(place_name(&graph[NodeId(2)]), "Ashfield");
    assert_eq!(graph[NodeId(1)].location, None);
    assert_eq!(place_name(&graph[NodeId(1)]), "(1, 0)");
}

#[test]
fn gives_a_switch_two_rails_and_lies_it_on_the_main_one() {
    let graph = build_graph(&passing_loop());
    let sw = &graph[node_at(&graph, cell(2, 0)).unwrap()];
    assert_eq!(sw.rails.len(), 2);
    let lie = usize::try_from(sw.default_lie.0).unwrap();
    assert!(!sw.rails[lie].secondary);
    assert_eq!(sw.paths.len(), 4);
    assert_eq!(sw.occ_keys[0], sw.occ_keys[1]);
}

#[test]
fn only_a_flyover_has_a_key_for_each_rail() {
    let keys = |flyover| {
        let graph = build_graph(&crossing_lines(flyover));
        let node = node_at(&graph, cell(4, 2)).unwrap().0;
        [seg(node, 3, 5), seg(node, 1, 7)].map(|seg| occ_key_of(&graph, seg))
    };
    let [across, down] = keys(false);
    assert_eq!(across, down);
    let [across, down] = keys(true);
    assert_ne!(across, down);
}

#[test]
fn keeps_a_line_joined_through_a_named_location_riding_on_it() {
    let mut map = line("X----X");
    let block = map.add_named_location(2 * CELL, 0).unwrap();
    let text = map.create_add_text(
        f64::from(2 * CELL),
        0.0,
        "Junction",
        rail_core::elements::Font::new("sans-serif", 12.0),
    );
    map.set_name(NamedRef::NamedLocation(block), Some(text));
    let graph = build_graph(&map);
    assert_eq!(graph.nodes.0.len(), 6);
    assert_eq!(step_from(&graph, NodeId(1), 5), step(2, 3));
    assert_eq!(graph[NodeId(2)].location.as_deref(), Some("Junction"));
}

#[test]
fn track_that_is_not_squarely_in_a_cell_is_in_the_graph_but_in_no_cell() {
    let mut map = RailMap::new();
    let data = rail_core::track::TrackData::new(Subtype::Straight(StraightType::StraightH));
    map.add_track(data, 8, 0).unwrap();
    map.add_track(data, 24, 0).unwrap();
    let graph = build_graph(&map);
    assert_eq!(step_from(&graph, NodeId(0), 5), step(1, 3));
    assert!(graph.by_cell.is_empty());
}

fn diagonal_keys_at(map: &RailMap, at: Cell) -> Vec<u32> {
    let graph = build_graph(map);
    let node = node_at(&graph, at).unwrap();
    let segs = graph[node]
        .paths
        .iter()
        .map(|p| seg(node.0, p.entry, p.exit));
    segs.flat_map(|seg| diagonal_keys_of(&graph, seg)).collect()
}

#[test]
fn gives_both_cells_of_a_diagonal_one_key_and_the_one_across_it_another() {
    let map = crossed_diagonals(false);
    let rising = diagonal_keys_at(&map, cell(3, 0))[0];
    let falling = diagonal_keys_at(&map, cell(4, 0))[0];
    assert_eq!(crossing_diagonal(rising), falling);
    assert!(diagonal_keys_at(&map, cell(4, 1)).contains(&rising));
    assert!(diagonal_keys_at(&map, cell(3, 1)).contains(&falling));
    assert!(diagonal_keys_at(&map, cell(2, 0)).is_empty());
}

#[test]
fn does_not_count_dead_ends_whose_open_sides_face_each_other_over_the_corner() {
    for (kind, right_lower, left_upper) in [
        (TrackKind::Buffer, "BUFFERLEFTUP", "BUFFERRIGHTDOWN"),
        (TrackKind::Exit, "EXITLEFTUP", "EXITRIGHTDOWN"),
        (TrackKind::Linked, "LINKLEFTUP", "LINKRIGHTDOWN"),
    ] {
        let mut map = RailMap::new();
        place(&mut map, 0, 0, TrackKind::Straight, "STRAIGHTRIGHTUP");
        place(&mut map, 1, 1, TrackKind::Straight, "STRAIGHTRIGHTUP");
        place(&mut map, 1, 0, kind, right_lower);
        place(&mut map, 0, 1, kind, left_upper);
        assert!(build_graph(&map).diagonals.iter().all(Option::is_none));
    }
}

#[test]
fn joins_crossings_on_parallel_tracks_side_by_side_into_one() {
    let mut map = RailMap::new();
    for (gx, gy, subtype) in [
        (0, 0, "STRAIGHTH"),
        (0, 1, "STRAIGHTH"),
        (0, 2, "STRAIGHTH"),
        (0, 4, "STRAIGHTH"),
        (2, 0, "STRAIGHTV"),
        (3, 0, "STRAIGHTV"),
    ] {
        place_with(
            &mut map,
            gx,
            gy,
            TrackKind::Straight,
            subtype,
            level_crossing(),
        );
    }
    let graph = build_graph(&map);
    let cells: Vec<Vec<Cell>> = graph
        .crossings
        .iter()
        .map(|lc| lc.nodes.iter().map(|&id| graph[id].cell).collect())
        .collect();
    assert_eq!(
        cells,
        [
            vec![cell(0, 0), cell(0, 1), cell(0, 2)],
            vec![cell(2, 0), cell(3, 0)],
            vec![cell(0, 4)],
        ]
    );
}
