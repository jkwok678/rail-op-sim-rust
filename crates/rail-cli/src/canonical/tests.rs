use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};

use super::*;

fn form<T: Serialize + ?Sized>(value: &T) -> String {
    let mut canonical = Canonical::default();
    String::from_utf8(canonical.write(value).unwrap().to_vec()).unwrap()
}

#[derive(Serialize)]
enum Shape {
    Unit,
    One(i32),
    Two(i32, i32),
    Named { b: i32, a: i32 },
}

#[test]
fn numbers_are_as_javascript_writes_them() {
    for (number, text) in [
        (1.0, "1"),
        (-1.5, "-1.5"),
        (0.0, "0"),
        (-0.0, "-0"),
        (1e-7, "1e-7"),
        (0.000001, "0.000001"),
        (1e21, "1e+21"),
        (1e20, "100000000000000000000"),
        (0.1 + 0.2, "0.30000000000000004"),
    ] {
        assert_eq!(form(&number), text);
    }
    assert_eq!(form(&(-3_i32, 7_u8)), "[-3,7]");
    assert_eq!(form(&MAX_SAFE_INTEGER), "9007199254740991");
}

#[test]
fn strings_are_escaped_as_javascript_escapes_them() {
    assert_eq!(
        form("a\"\\\u{8}\t\n\u{c}\r\u{1}\u{1f}é\u{7f}\u{2028}😀"),
        "\"a\\\"\\\\\\b\\t\\n\\f\\r\\u0001\\u001fé\u{7f}\u{2028}😀\""
    );
}

#[test]
fn keys_are_in_utf16_order_at_every_depth() {
    #[derive(Serialize)]
    struct Unordered {
        b: BTreeMap<u32, bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        left_out: Option<u8>,
        a: Option<u8>,
    }
    let value = Unordered {
        b: [(2, true), (10, false)].into(),
        left_out: None,
        a: None,
    };
    assert_eq!(form(&value), r#"{"a":null,"b":{"10":false,"2":true}}"#);
    // why: U+FF5E is one code unit above the surrogates U+1F600 is made of, but its UTF-8 sorts first.
    assert_eq!(
        form(&json!({"\u{ff5e}": 1, "😀": 2, "": {}})),
        "{\"\":{},\"😀\":2,\"\u{ff5e}\":1}"
    );
}

#[test]
fn enums_are_tagged_from_outside() {
    let shapes = [
        Shape::Unit,
        Shape::One(1),
        Shape::Two(1, 2),
        Shape::Named { b: 1, a: 2 },
    ];
    assert_eq!(
        form(&shapes),
        r#"["Unit",{"One":1},{"Two":[1,2]},{"Named":{"a":2,"b":1}}]"#
    );
}

#[test]
fn what_javascript_cannot_hold_is_refused() {
    let mut canonical = Canonical::default();
    assert!(canonical.write(&f64::NAN).is_err());
    assert!(canonical.write(&f64::INFINITY).is_err());
    assert!(canonical.write(&(MAX_SAFE_INTEGER + 1)).is_err());
    // why: a refused value must not leak into the next one.
    assert!(canonical.write(&json!({"a": u64::MAX})).is_err());
    assert_eq!(canonical.write(&json!({"b": 1})).unwrap(), b"{\"b\":1}");
}

#[test]
fn json_text_keeps_its_numbers() {
    let text = "[-0,0,-0.1,5e-324,1.7976931348623157e+308,0.30000000000000004]";
    let value: Value = serde_json::from_str(text).unwrap();
    assert_eq!(form(&value), text);
    let floats: Vec<f64> = serde_json::from_str(text).unwrap();
    assert_eq!(form(&floats), text);
}

#[test]
fn hashes_as_the_published_vectors_say() {
    assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
}
