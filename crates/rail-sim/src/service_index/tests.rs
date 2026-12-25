use rail_core::timetable::{Service, Timetable};

use super::index_services;

fn service(reference: &str, description: &str) -> Service {
    Service {
        reference: reference.to_owned(),
        description: Some(description.to_owned()),
        train: None,
        actions: Vec::new(),
        repeat: None,
    }
}

fn timetable(services: Vec<Service>) -> Timetable {
    Timetable {
        version: 1,
        title: None,
        start_time: 0.0,
        services,
        comments: Vec::new(),
    }
}

#[test]
fn finds_each_service_by_its_ref() {
    let services = vec![service("1A01", "a"), service("2B01", "b")];
    let index = index_services(&timetable(services.clone()));
    assert_eq!(index.get("1A01"), Some(&services[0]));
    assert_eq!(index.get("2B01"), Some(&services[1]));
    assert_eq!(index.get("9Z99"), None);
}

#[test]
fn keeps_the_first_of_a_repeated_ref() {
    let services = vec![service("1A01", "first"), service("1A01", "second")];
    let index = index_services(&timetable(services.clone()));
    assert_eq!(index.get("1A01"), Some(&services[0]));
}
