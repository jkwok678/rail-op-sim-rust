//! The railways a new player can operate without building anything.

use super::{
    DocumentError, DocumentFileFormat, RailwayFile, TimetableFile, railway_from_text,
    timetable_from_text,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenarioTimetable {
    pub id: &'static str,
    pub label: &'static str,
    pub services: usize,
    pub yaml: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scenario {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub credit: &'static str,
    pub railway: &'static str,
    pub timetables: &'static [ScenarioTimetable],
    /// why: the timetable the RailOS release's own session opens.
    pub default_timetable: &'static str,
}

pub const SCENARIOS: &[Scenario] = &[LLANDUDNO_JUNCTION, LEA_VALLEY];

const LLANDUDNO_JUNCTION: Scenario = Scenario {
    id: "llandudno-junction",
    name: "Llandudno Junction",
    description: "The railway around Llandudno Junction in North Wales: the North Wales Coast line and the Conwy Valley branch.",
    credit: "By Krizar, with Daniel Gill, for RailOS",
    railway: include_str!("../../../../scenarios/llandudno-junction/railway.yaml"),
    default_timetable: "fri-0700-1100",
    timetables: &[
        ScenarioTimetable {
            id: "fri-0700-1100",
            label: "Friday 07:00–11:00",
            services: 26,
            yaml: include_str!(
                "../../../../scenarios/llandudno-junction/timetables/fri-0700-1100.yaml"
            ),
        },
        ScenarioTimetable {
            id: "0600",
            label: "From 06:00",
            services: 96,
            yaml: include_str!("../../../../scenarios/llandudno-junction/timetables/0600.yaml"),
        },
        ScenarioTimetable {
            id: "0800",
            label: "From 08:00",
            services: 82,
            yaml: include_str!("../../../../scenarios/llandudno-junction/timetables/0800.yaml"),
        },
        ScenarioTimetable {
            id: "1000",
            label: "From 10:00",
            services: 73,
            yaml: include_str!("../../../../scenarios/llandudno-junction/timetables/1000.yaml"),
        },
        ScenarioTimetable {
            id: "1200",
            label: "From 12:00",
            services: 60,
            yaml: include_str!("../../../../scenarios/llandudno-junction/timetables/1200.yaml"),
        },
        ScenarioTimetable {
            id: "1400",
            label: "From 14:00",
            services: 45,
            yaml: include_str!("../../../../scenarios/llandudno-junction/timetables/1400.yaml"),
        },
        ScenarioTimetable {
            id: "1600",
            label: "From 16:00",
            services: 33,
            yaml: include_str!("../../../../scenarios/llandudno-junction/timetables/1600.yaml"),
        },
        ScenarioTimetable {
            id: "1800",
            label: "From 18:00",
            services: 24,
            yaml: include_str!("../../../../scenarios/llandudno-junction/timetables/1800.yaml"),
        },
    ],
};

pub const LEA_VALLEY: Scenario = Scenario {
    id: "lea-valley",
    name: "Lea Valley",
    description: "The Lea Valley Lines out of London Liverpool Street, to Chingford, Enfield Town, Cheshunt and Hertford East.",
    credit: "By Oxalin, for RailOS",
    railway: include_str!("../../../../test-data/Lea Valley.railway.yaml"),
    default_timetable: "0424",
    timetables: &[ScenarioTimetable {
        id: "0424",
        label: "From 04:24",
        services: 564,
        yaml: include_str!("../../../../test-data/Lea Valley Lines 2022.timetable.yaml"),
    }],
};

/// why: kept out of `SCENARIOS`, because it only makes sense with the tutorial's steps beside it.
pub const TUTORIAL: Scenario = Scenario {
    id: "tutorial",
    name: "the tutorial",
    description: "One line with one station and one train.",
    credit: "",
    railway: include_str!("../../../../scenarios/tutorial/railway.yaml"),
    default_timetable: "0800",
    timetables: &[ScenarioTimetable {
        id: "0800",
        label: "Tutorial",
        services: 1,
        yaml: include_str!("../../../../scenarios/tutorial/timetable.yaml"),
    }],
};

/// why: kept out of `SCENARIOS` for the same reason.
pub const PASSING_LOOP: Scenario = Scenario {
    id: "passing-loop",
    name: "the passing loop tutorial",
    description: "A single line with a passing loop and two trains.",
    credit: "",
    railway: include_str!("../../../../scenarios/passing-loop/railway.yaml"),
    default_timetable: "0800",
    timetables: &[ScenarioTimetable {
        id: "0800",
        label: "Passing loop tutorial",
        services: 2,
        yaml: include_str!("../../../../scenarios/passing-loop/timetable.yaml"),
    }],
};

pub fn load_scenario(
    scenario: &Scenario,
    timetable_id: &str,
) -> Result<(RailwayFile, TimetableFile), DocumentError> {
    let entry = scenario
        .timetables
        .iter()
        .find(|timetable| timetable.id == timetable_id)
        .ok_or_else(|| DocumentError::NoSuchTimetable {
            scenario: scenario.name.to_owned(),
            id: timetable_id.to_owned(),
        })?;
    let format = DocumentFileFormat::Yaml;
    Ok((
        railway_from_text(scenario.name, scenario.railway, format)?,
        timetable_from_text(entry.label, entry.yaml, format)?,
    ))
}
