use serde_json::{Value, json};

use super::first_difference;

fn differ(want: Value, got: Value) -> Option<String> {
    first_difference(&want, &got, "state")
}

#[test]
fn equal_values_have_none() {
    let value = json!({"a": [1, null, "x"], "b": {"c": true}});
    assert_eq!(differ(value.clone(), value), None);
    assert_eq!(differ(json!([1, -2]), json!([1.0, -2.0])), None);
}

#[test]
fn the_first_one_is_named_by_its_path() {
    for (want, got, told) in [
        (
            json!({"trains": [{"speed": 1.5}]}),
            json!({"trains": [{"speed": 1.25}]}),
            "state.trains.0.speed: the trace has 1.5, the engine gives 1.25",
        ),
        (
            json!([1]),
            json!([1, "x"]),
            "state.1: the trace has nothing, the engine gives \"x\"",
        ),
        (
            json!({"a": 1}),
            json!({}),
            "state.a: the trace has 1, the engine gives nothing",
        ),
        (
            json!({}),
            json!({"a": null}),
            "state.a: the trace has nothing, the engine gives null",
        ),
        (
            json!([]),
            json!({}),
            "state: the trace has [], the engine gives {}",
        ),
        (
            json!(-0.0),
            json!(0),
            "state: the trace has -0, the engine gives 0",
        ),
    ] {
        assert_eq!(differ(want, got).as_deref(), Some(told));
    }
}
