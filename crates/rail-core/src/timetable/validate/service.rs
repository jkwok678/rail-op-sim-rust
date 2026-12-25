//! The checks on one service: its name, repeat, shape and train.

use super::{At, IssueCode, IssueList, is_within, joins, last_index, times};
use crate::js;
use crate::timetable::types::{
    ActionKind, FINISH_KINDS, MAX_SERVICE_REF_LENGTH, Repeat, START_KINDS, Service, Timetable,
    creates_train, is_finish_action, is_start_action,
};

pub(super) fn validate_service(tt: &Timetable, service: &Service, out: &mut IssueList) {
    validate_ref(&service.reference, out);
    if let Some(repeat) = &service.repeat {
        validate_repeat(&service.reference, repeat, out);
    }
    if !validate_shape(service, out) {
        return;
    }
    validate_train_presence(service, out);
    times::validate_times(tt, service, out);
    joins::check_join_is_reached(service, out);
}

fn validate_ref(reference: &str, out: &mut IssueList) {
    let at = At::Service(reference);
    if js::trim(reference).is_empty() {
        out.error(IssueCode::EmptyRef, "A service has no headcode.", at);
    } else if reference.encode_utf16().count() > MAX_SERVICE_REF_LENGTH {
        out.error(
            IssueCode::RefTooLong,
            format!("\"{reference}\" is longer than {MAX_SERVICE_REF_LENGTH} characters."),
            at,
        );
    }
}

fn ends_in_two_digits(reference: &str) -> bool {
    let mut last = reference.bytes().rev();
    [last.next(), last.next()]
        .iter()
        .all(|byte| byte.is_some_and(|b| b.is_ascii_digit()))
}

fn validate_repeat(reference: &str, repeat: &Repeat, out: &mut IssueList) {
    let at = At::Service(reference);
    let positive = repeat.interval_minutes > 0.0;
    if !positive {
        out.error(
            IssueCode::RepeatInterval,
            "A repeat must have an interval of at least one minute.",
            at,
        );
    }
    if repeat.count < 1 {
        out.error(
            IssueCode::RepeatCount,
            "A repeat must run at least once more.",
            at,
        );
    }
    if repeat.headcode_increment < 0 {
        out.error(
            IssueCode::RepeatIncrement,
            "A repeat's headcode increment must be zero or a positive whole number.",
            at,
        );
    }
    // why: RailOS numbers each repeat from the headcode's numeric tail, so that tail has to be digits.
    if repeat.headcode_increment > 0 && !ends_in_two_digits(reference) {
        out.error(
            IssueCode::RepeatHeadcode,
            format!("\"{reference}\" must end in two digits for its repeats to be numbered."),
            at,
        );
    }
}

fn names(kinds: &[ActionKind]) -> String {
    let names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
    names.join(", ")
}

/// why: false when the service has no actions, so the checks after this have nothing to read.
fn validate_shape(service: &Service, out: &mut IssueList) -> bool {
    let reference = service.reference.as_str();
    let (Some(first), Some(last)) = (service.actions.first(), service.actions.last()) else {
        out.error(
            IssueCode::NoActions,
            format!("\"{reference}\" does nothing."),
            At::Service(reference),
        );
        return false;
    };

    if !is_start_action(first) {
        out.error(
            IssueCode::NoStart,
            format!(
                "\"{reference}\" must begin with a start action ({}).",
                names(START_KINDS)
            ),
            At::Action(reference, 0),
        );
    }
    let last_index = last_index(service);
    if !is_finish_action(last) {
        out.error(
            IssueCode::NoFinish,
            format!(
                "\"{reference}\" must end with a finish action ({}).",
                names(FINISH_KINDS)
            ),
            At::Action(reference, last_index),
        );
    }

    for (i, action) in service.actions.iter().enumerate() {
        if i > 0 && is_start_action(action) {
            out.error(
                IssueCode::StartNotFirst,
                format!(
                    "\"{}\" can only be a service's first action.",
                    action.kind()
                ),
                At::Action(reference, i),
            );
        }
        if i < last_index && is_finish_action(action) {
            out.error(
                IssueCode::ActionAfterFinish,
                format!("\"{reference}\" carries on after it finishes."),
                At::Action(reference, i),
            );
        }
    }
    true
}

fn validate_train_presence(service: &Service, out: &mut IssueList) {
    let reference = service.reference.as_str();
    let start_creates_train = service.actions.first().is_some_and(creates_train);
    if start_creates_train && service.train.is_none() {
        out.error(
            IssueCode::MissingTrain,
            format!("\"{reference}\" puts a new train on the railway, so it needs a train type."),
            At::Service(reference),
        );
    }
    // why: a train that is ignored cannot be wrong, so its figures are checked only where they are used.
    if start_creates_train {
        validate_train_spec(service, out);
    } else if service.train.is_some() {
        // why: RailOS ignores a spec on a follow-on, because the train already exists; warn instead of dropping it.
        out.warn(
            IssueCode::UnusedTrain,
            format!("\"{reference}\" takes over an existing train, so its train type is ignored."),
            At::Service(reference),
        );
    }
}

fn validate_train_spec(service: &Service, out: &mut IssueList) {
    let Some(spec) = &service.train else {
        return;
    };
    let mut refuse = |message: &str| {
        out.error(
            IssueCode::TrainSpec,
            message,
            At::Service(&service.reference),
        );
    };
    for (value, label) in [
        (spec.max_speed_kmh, "maximum speed"),
        (spec.mass_tonnes, "mass"),
        (spec.brake_force_tonnes, "brake force"),
    ] {
        let positive = value > 0.0;
        if !positive {
            refuse(&format!("A train's {label} must be above zero."));
        }
    }
    // why: RailOS allows no power, for stock that waits for another train to take it away.
    if !is_within(spec.power_kw, 0.0, f64::INFINITY) {
        refuse("A train's power cannot be negative.");
    }
    if spec.start_speed_kmh < 0.0 {
        refuse("A train's starting speed cannot be negative.");
    }
    if spec.start_speed_kmh > spec.max_speed_kmh {
        refuse("A train cannot start above its own maximum speed.");
    }
    if spec
        .signaller_speed_kmh
        .is_some_and(|speed| speed.is_nan() || speed <= 0.0)
    {
        refuse("A signaller speed limit must be above zero.");
    }
}
