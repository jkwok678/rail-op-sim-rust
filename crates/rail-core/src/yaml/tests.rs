use serde::{Deserialize, Serialize};

use super::{YamlError, from_str, to_string};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Data {
    Straight { subtype: String },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Piece {
    data: Data,
    main_speed: f64,
    name: Option<String>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Railway {
    tracks: Vec<Piece>,
}

fn message<T: std::fmt::Debug>(result: Result<T, YamlError>) -> String {
    result.unwrap_err().to_string()
}

const PIECE: &str = "- data:\n    kind: straight\n    subtype: A\n  mainSpeed: 16\n";

#[test]
fn writes_a_whole_number_without_a_point_and_lays_out_as_the_web_app_does() {
    let railway: Railway = from_str(&format!("tracks:\n{PIECE}")).unwrap();
    assert_eq!(
        to_string(&railway).unwrap(),
        "tracks:\n  - data:\n      kind: straight\n      subtype: A\n    mainSpeed: 16\n    name: null\n"
    );
}

#[test]
fn keeps_every_digit_of_a_float() {
    let values = vec![
        0.1,
        0.1 + 0.2,
        1.0 / 3.0,
        -0.0,
        1e-7,
        1e21,
        1e300,
        5e-324,
        f64::MAX,
        9_007_199_254_740_993.0,
        -9_223_372_036_854_775_808.0,
        1e19,
    ];
    let read: Vec<f64> = from_str(&to_string(&values).unwrap()).unwrap();
    let bits = |all: &[f64]| all.iter().map(|n| n.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&read), bits(&values));
}

#[test]
fn names_the_bad_field_by_its_path() {
    let good = format!("tracks:\n{PIECE}{PIECE}");
    let bad = good.replacen("mainSpeed: 16", "mainSpeed: '16'", 2);
    assert!(message(from_str::<Railway>(&bad)).starts_with("tracks.0.mainSpeed: "));

    let second = format!("tracks:\n{PIECE}{}", PIECE.replace("16", "fast"));
    assert!(message(from_str::<Railway>(&second)).starts_with("tracks.1.mainSpeed: "));

    let missing = format!("tracks:\n{}", PIECE.replace("  mainSpeed: 16\n", ""));
    let said = message(from_str::<Railway>(&missing));
    assert!(
        said.starts_with("tracks.0: ") && said.contains("mainSpeed"),
        "{said}"
    );

    let kind = format!("tracks:\n{}", PIECE.replace("straight", "bent"));
    assert!(message(from_str::<Railway>(&kind)).starts_with("tracks.0.data.kind: "));
}

#[test]
fn tells_broken_text_from_a_wrong_document() {
    for text in ["[", "a: 1\na: 2", "tracks: []\n---\ntracks: []"] {
        assert!(
            matches!(from_str::<Railway>(text), Err(YamlError::Syntax(_))),
            "{text}"
        );
    }
    for text in ["", "tracks: 1"] {
        assert!(
            matches!(from_str::<Railway>(text), Err(YamlError::Field { .. })),
            "{text}"
        );
    }
}

#[test]
fn reads_words_as_yaml_1_2_does() {
    #[derive(Debug, Deserialize)]
    struct Flag {
        on: bool,
    }
    assert!(from_str::<Flag>("on: true").unwrap().on);
    assert!(from_str::<Flag>("on: yes").is_err());
    let words: Vec<String> = from_str("[yes, on, 06:00, 1_000]").unwrap();
    assert_eq!(words, ["yes", "on", "06:00", "1_000"]);
}

#[test]
fn refuses_an_alias_bomb() {
    let mut bomb = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
    for level in 1..10 {
        let below = format!("*a{}", level - 1);
        let items = vec![below; 10].join(", ");
        bomb.push_str(&format!("a{level}: &a{level} [{items}]\n"));
    }
    assert!(from_str::<serde_json::Value>(&bomb).is_err());
}

#[test]
fn reads_a_railway_far_larger_than_ours() {
    let text = format!("tracks:\n{}", PIECE.repeat(60_000));
    assert_eq!(from_str::<Railway>(&text).unwrap().tracks.len(), 60_000);
}
