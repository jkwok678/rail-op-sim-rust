use proptest::prelude::*;

use super::*;

fn number() -> impl Strategy<Value = f64> {
    prop_oneof![
        (0..200_000).prop_map(f64::from),
        any::<f64>().prop_filter("finite, and not negative", |n| {
            n.is_finite() && n.is_sign_positive()
        }),
    ]
}

fn cell() -> impl Strategy<Value = Cell> {
    any::<(i32, i32)>()
        .prop_filter("within the limit", |&(gx, gy)| {
            gx != i32::MIN && gy != i32::MIN
        })
        .prop_map(|(gx, gy)| Cell { gx, gy })
}

fn any_action() -> impl Strategy<Value = Action> {
    let fields = (
        any::<Option<bool>>(),
        any::<Option<bool>>(),
        [number(), number()],
        [
            prop::option::of(number()),
            prop::option::of(number()),
            prop::option::of(number()),
        ],
        ["\\PC{0,8}", "\\PC{0,8}"],
        prop::collection::vec(cell(), 2..4),
    );
    (prop::sample::select(ActionKind::ALL), fields).prop_map(
        |(kind, (warning, control, [time, speed], [a, b, c], [one, two], cells))| {
            let mut all = json!({
                "kind": kind, "time": time, "maxSpeedKmh": speed, "location": one,
                "description": one, "fromRef": one, "nextRef": one, "newRef": one,
                "otherRef": two, "rear": cells[0], "front": cells[1], "exits": cells,
            });
            for (name, value) in [
                ("warning", json!(warning)),
                ("signallerControl", json!(control)),
                ("arrive", json!(a)),
                ("depart", json!(b)),
                ("minDwellSeconds", json!(c)),
                ("massPercent", json!(a)),
                ("powerPercent", json!(b)),
            ] {
                if !value.is_null() {
                    all[name] = value;
                }
            }
            action(all)
        },
    )
}

fn any_train() -> impl Strategy<Value = TrainSpec> {
    (
        [number(), number(), number(), number(), number()],
        prop::option::of(number()),
    )
        .prop_map(|([a, b, c, d, e], signaller_speed_kmh)| TrainSpec {
            start_speed_kmh: a,
            max_speed_kmh: b,
            mass_tonnes: c,
            brake_force_tonnes: d,
            power_kw: e,
            signaller_speed_kmh,
        })
}

fn any_service() -> impl Strategy<Value = Service> {
    let repeat = (number(), -200..200_i64, 0..200_i64).prop_map(
        |(interval_minutes, headcode_increment, count)| Repeat {
            interval_minutes,
            headcode_increment,
            count,
        },
    );
    (
        "\\PC{0,8}",
        any::<Option<String>>(),
        prop::option::of(any_train()),
        prop::collection::vec(any_action(), 0..5),
        prop::option::of(repeat),
    )
        .prop_map(|(reference, description, train, actions, repeat)| Service {
            reference,
            description,
            train,
            actions,
            repeat,
        })
}

fn any_timetable() -> impl Strategy<Value = Timetable> {
    (
        any::<Option<String>>(),
        number(),
        prop::collection::vec(any_service(), 0..5),
        prop::collection::vec((any::<String>(), 0..5_usize), 0..4),
    )
        .prop_map(|(title, start_time, services, comments)| {
            let comments = comments
                .into_iter()
                .map(|(text, above)| TimetableComment { text, above })
                .collect();
            let timetable = Timetable {
                version: 1,
                title,
                start_time,
                services,
                comments,
            };
            with_entries(&timetable, entries_of(&timetable).iter().map(|e| e.entry))
        })
}

proptest! {
    #[test]
    fn the_list_of_entries_turns_back_into_the_same_timetable(from in any_timetable()) {
        let entries = entries_of(&from).into_iter().map(|e| e.entry);
        prop_assert_eq!(with_entries(&from, entries), from);
    }

    #[test]
    fn any_timetable_survives_a_save(from in any_timetable()) {
        let text = from.to_yaml().unwrap();
        prop_assert_eq!(Timetable::from_yaml(&text).unwrap(), from);
    }
}
