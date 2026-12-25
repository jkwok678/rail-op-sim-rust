use rail_core::timetable::Service;

use crate::fixtures::actions::*;
use crate::fixtures::{line, service, session_with, timetable};
use crate::types::SimCommand;

#[test]
fn runs_the_first_service_when_a_timetable_repeats_a_ref() {
    let described = |description: &str, front: i32| Service {
        description: Some(description.to_owned()),
        ..service(
            "1A01",
            vec![start("06:00", front - 1, front), remain_here()],
        )
    };
    let services = vec![described("first", 2), described("second", 6)];
    let mut s = session_with(&line("X-------X"), timetable(services));
    s.handle(SimCommand::Run);
    s.advance(1.0);
    let trains = s.state().trains.iter();
    let descriptions: Vec<&str> = trains.map(|train| train.description.as_str()).collect();
    assert_eq!(descriptions, ["first"]);
}
