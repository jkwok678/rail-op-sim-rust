//! The text list, spreadsheet and analysis file, byte for byte as the web app writes them.
//! The expected files come from `node tools/timetable-export-check/check.ts --expected`.

use std::error::Error;

use rail_core::map::RailMap;
use rail_core::timetable::{
    Action, ClashRanges, Timetable, analyse_timetable, describe_cell, timetable_analysis_file,
    timetable_spreadsheet, timetable_text_list,
};

fn matches_the_web_app(
    railway: &str,
    timetable: &str,
    expected: [&str; 3],
) -> Result<(), Box<dyn Error>> {
    let map = RailMap::from_yaml(railway)?;
    let timetable = Timetable::from_yaml(timetable)?;
    let lookup = |cell| describe_cell(&map, cell);
    let within = ClashRanges {
        arrivals: 3,
        departures: 3,
    };
    let analysis = analyse_timetable(&timetable, &map, within);
    let [list, spreadsheet, file] = expected;
    assert_eq!(timetable_text_list(&timetable, &lookup), list);
    assert_eq!(timetable_spreadsheet(&timetable, &lookup), spreadsheet);
    assert_eq!(timetable_analysis_file(&analysis, &timetable), file);
    Ok(())
}

macro_rules! scenario {
    ($test:ident, $folder:literal) => {
        #[test]
        fn $test() -> Result<(), Box<dyn Error>> {
            matches_the_web_app(
                include_str!(concat!("../../../scenarios/", $folder, "/railway.yaml")),
                include_str!(concat!("../../../scenarios/", $folder, "/timetable.yaml")),
                [
                    include_str!(concat!("timetable_exports/", $folder, "/list.txt")),
                    include_str!(concat!("timetable_exports/", $folder, "/spreadsheet.csv")),
                    include_str!(concat!("timetable_exports/", $folder, "/analysis.csv")),
                ],
            )
        }
    };
}

scenario!(the_tutorial, "tutorial");
scenario!(the_passing_loop, "passing-loop");

/// How many lines a service's run takes in the text list.
fn lines_of(action: &Action) -> usize {
    match action {
        Action::Stop(stop) if stop.arrive.is_some() && stop.depart.is_some() => {
            1 + usize::from(stop.arrive != stop.depart)
        }
        _ => 1,
    }
}

#[test]
fn the_lea_valley_exports_have_a_line_for_every_event_of_every_run() -> Result<(), Box<dyn Error>> {
    let map = RailMap::from_yaml(include_str!("../../../test-data/Lea Valley.railway.yaml"))?;
    let timetable = Timetable::from_yaml(include_str!(
        "../../../test-data/Lea Valley Lines 2022.timetable.yaml"
    ))?;
    let lookup = |cell| describe_cell(&map, cell);

    let list = timetable_text_list(&timetable, &lookup);
    let lines: Vec<&str> = list.lines().skip(2).collect();
    let expected: usize = timetable
        .services
        .iter()
        .map(|service| {
            let runs = 1 + service.repeat.map_or(0, |repeat| repeat.count);
            service.actions.iter().map(lines_of).sum::<usize>() * runs as usize
        })
        .sum();
    assert_eq!(lines.len(), expected);
    assert!(lines.iter().map(|line| line.get(..5)).is_sorted());
    assert!(!lines.iter().any(|line| line.contains("unknown place")));
    let enters_by_name = |line: &&str| {
        line.split_once(" Enters at ")
            .is_some_and(|(_, place)| place.starts_with(|c: char| c.is_ascii_uppercase()))
    };
    assert!(lines.iter().any(enters_by_name));

    let csv = timetable_spreadsheet(&timetable, &lookup);
    let is_time = |cell: &&str| {
        let at = cell.rsplit_once(" at ").map_or(*cell, |(_, time)| time);
        at.len() == 5 && at.get(2..3) == Some(":")
    };
    let times = csv
        .split("\r\n")
        .skip(1)
        .flat_map(|row| row.split(',').skip(1).filter(is_time))
        .count();
    assert_eq!(times, lines.len());
    Ok(())
}
