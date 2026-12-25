//! What is wrong with a timetable, on its own and on a railway.

mod against_map;
mod joins;
mod references;
mod service;
mod shuttles;
mod times;

use indexmap::{IndexMap, IndexSet};
use serde::Serialize;

pub use against_map::validate_timetable_against_map;
pub use times::allows_warning;

use super::types::{Service, ServiceRef, Timetable};
use crate::enums::string_enum;
use crate::map::RailMap;

string_enum! {
    Severity {
        Error => "error",
        Warning => "warning",
    }
}

string_enum! {
    IssueCode {
        UnsupportedVersion => "unsupported-version",
        InvalidStartTime => "invalid-start-time",
        NoServices => "no-services",
        DuplicateRef => "duplicate-ref",
        EmptyRef => "empty-ref",
        RefTooLong => "ref-too-long",
        RepeatInterval => "repeat-interval",
        RepeatCount => "repeat-count",
        RepeatIncrement => "repeat-increment",
        RepeatHeadcode => "repeat-headcode",
        NoActions => "no-actions",
        NoStart => "no-start",
        NoFinish => "no-finish",
        StartNotFirst => "start-not-first",
        ActionAfterFinish => "action-after-finish",
        MissingTrain => "missing-train",
        UnusedTrain => "unused-train",
        TrainSpec => "train-spec",
        StartBeforeTimetable => "start-before-timetable",
        WarningNotAllowed => "warning-not-allowed",
        InvalidTime => "invalid-time",
        JoinNeedsStop => "join-needs-stop",
        SplitShares => "split-shares",
        DepartBeforeArrive => "depart-before-arrive",
        StopWithoutTime => "stop-without-time",
        InvalidDwell => "invalid-dwell",
        TimeGoesBackwards => "time-goes-backwards",
        UnknownServiceRef => "unknown-service-ref",
        SelfReference => "self-reference",
        ReferenceTimeMismatch => "reference-time-mismatch",
        RepeatMismatch => "repeat-mismatch",
        UnmatchedReference => "unmatched-reference",
        AmbiguousReference => "ambiguous-reference",
        ShuttleNeedsRepeat => "shuttle-needs-repeat",
        ShuttleNoRepeat => "shuttle-no-repeat",
        ShuttleStartSpeed => "shuttle-start-speed",
        ShuttleRepeatMismatch => "shuttle-repeat-mismatch",
        ShuttleTime => "shuttle-time",
        ShuttleIntegrity => "shuttle-integrity",
        RailwayIncomplete => "railway-incomplete",
        UnknownLocation => "unknown-location",
        NoExit => "no-exit",
        ExitNotTrack => "exit-not-track",
        ExitNotExit => "exit-not-exit",
        StartNotTrack => "start-not-track",
        StartSameCell => "start-same-cell",
        StartOnExit => "start-on-exit",
        StartOnLevelCrossing => "start-on-level-crossing",
        StartNotAdjacent => "start-not-adjacent",
        StartNotJoined => "start-not-joined",
    }
}

/// why: `code` is the stable identity the editor and the tests key on.
/// `message` is prose and may be reworded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimetableIssue {
    pub severity: Severity,
    pub code: IssueCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_ref: Option<ServiceRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_index: Option<usize>,
}

/// What an issue is about.
#[derive(Clone, Copy)]
enum At<'a> {
    Timetable,
    Service(&'a str),
    Action(&'a str, usize),
}

#[derive(Default)]
struct IssueList {
    issues: Vec<TimetableIssue>,
}

impl IssueList {
    fn error(&mut self, code: IssueCode, message: impl Into<String>, at: At<'_>) {
        self.push(Severity::Error, code, message.into(), at);
    }

    fn warn(&mut self, code: IssueCode, message: impl Into<String>, at: At<'_>) {
        self.push(Severity::Warning, code, message.into(), at);
    }

    fn push(&mut self, severity: Severity, code: IssueCode, message: String, at: At<'_>) {
        let (service_ref, action_index) = match at {
            At::Timetable => (None, None),
            At::Service(reference) => (Some(reference), None),
            At::Action(reference, index) => (Some(reference), Some(index)),
        };
        self.issues.push(TimetableIssue {
            severity,
            code,
            message,
            service_ref: service_ref.map(str::to_owned),
            action_index,
        });
    }
}

type ServicesByRef<'a> = IndexMap<&'a str, &'a Service>;

/// why: of services that share a name, the first is the one a link finds.
fn index_services_by_ref(tt: &Timetable) -> ServicesByRef<'_> {
    let mut by_ref = ServicesByRef::new();
    for service in &tt.services {
        by_ref.entry(&service.reference).or_insert(service);
    }
    by_ref
}

/// The index of a service's last action, which exists.
fn last_index(service: &Service) -> usize {
    service.actions.len().saturating_sub(1)
}

/// `false` for a value that is not a number.
fn is_within(value: f64, least: f64, most: f64) -> bool {
    value >= least && value <= most
}

/// why: judged from the timetable alone, so the editor can run it on every
/// keystroke and a test can exercise every rule without a map fixture.
pub fn validate_timetable_structure(tt: &Timetable) -> Vec<TimetableIssue> {
    let mut out = IssueList::default();

    if tt.version != 1 {
        out.error(
            IssueCode::UnsupportedVersion,
            format!("Unsupported timetable version {} (expected 1).", tt.version),
            At::Timetable,
        );
    }
    if !tt.start_time.is_finite() || tt.start_time < 0.0 {
        out.error(
            IssueCode::InvalidStartTime,
            "The timetable's start time is not a time.",
            At::Timetable,
        );
    }
    if tt.services.is_empty() {
        out.warn(
            IssueCode::NoServices,
            "The timetable has no services.",
            At::Timetable,
        );
    }

    let mut seen_refs = IndexSet::new();
    for service in &tt.services {
        let reference = service.reference.as_str();
        if !seen_refs.insert(reference) {
            out.error(
                IssueCode::DuplicateRef,
                format!("More than one service is called \"{reference}\"."),
                At::Service(reference),
            );
        }
        service::validate_service(tt, service, &mut out);
    }

    references::validate_cross_references(tt, &mut out);
    shuttles::validate_shuttles(tt, &mut out);
    out.issues
}

/// why: with no map only the structural half runs, which is correct while the
/// timetable is edited against a railway that is not loaded.
pub fn validate_timetable(tt: &Timetable, map: Option<&RailMap>) -> Vec<TimetableIssue> {
    let mut issues = validate_timetable_structure(tt);
    if let Some(map) = map {
        issues.extend(validate_timetable_against_map(tt, map));
    }
    issues
}

/// why: warnings do not stop a timetable running.
pub fn has_errors(issues: &[TimetableIssue]) -> bool {
    issues.iter().any(|i| i.severity == Severity::Error)
}

pub fn issues_for_service<'a>(
    issues: &'a [TimetableIssue],
    reference: &str,
) -> Vec<&'a TimetableIssue> {
    issues
        .iter()
        .filter(|i| i.service_ref.as_deref() == Some(reference))
        .collect()
}
