//! Finds a service by its reference.

use indexmap::IndexMap;
use rail_core::timetable::{Service, ServiceRef, Timetable};

/// why: looked up for every pending run on every step, so a scan of the timetable each time is the engine's largest cost.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ServiceIndex(IndexMap<ServiceRef, Service>);

impl ServiceIndex {
    pub fn get(&self, service: &str) -> Option<&Service> {
        self.0.get(service)
    }

    pub fn contains(&self, service: &str) -> bool {
        self.0.contains_key(service)
    }

    /// Every service, in timetable order.
    pub fn services(&self) -> impl Iterator<Item = &Service> {
        self.0.values()
    }
}

pub fn index_services(timetable: &Timetable) -> ServiceIndex {
    let mut index = IndexMap::new();
    for service in &timetable.services {
        // why: an imported timetable can repeat a ref, and the first one is the one that runs.
        if !index.contains_key(&service.reference) {
            index.insert(service.reference.clone(), service.clone());
        }
    }
    ServiceIndex(index)
}

#[cfg(test)]
mod tests;
