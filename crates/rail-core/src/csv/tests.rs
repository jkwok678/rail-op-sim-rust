use super::*;

fn one(value: &str) -> String {
    to_csv(&[vec![value.to_owned()]])
}

#[test]
fn starts_with_a_byte_order_mark_and_ends_every_row() {
    let rows = [
        vec!["a".to_owned(), String::new(), "b".to_owned()],
        vec![],
        vec!["\u{e9}".to_owned()],
    ];
    assert_eq!(to_csv(&rows), "\u{feff}a,,b\r\n\r\n\u{e9}\r\n");
}

#[test]
fn quotes_what_would_split_a_cell() {
    for (value, expected) in [
        ("a,b", "\"a,b\""),
        ("a;b", "\"a;b\""),
        ("a \"b\"", "\"a \"\"b\"\"\""),
        ("a\nb", "\"a\nb\""),
    ] {
        assert_eq!(one(value), format!("\u{feff}{expected}\r\n"));
    }
}

#[test]
fn stops_a_cell_running_as_a_formula() {
    for value in ["=1+1", "+1", "-1", "@SUM(A1)"] {
        assert_eq!(one(value), format!("\u{feff}'{value}\r\n"));
    }
}

#[test]
fn quotes_a_formula_as_well_when_it_needs_both() {
    assert_eq!(
        one("=HYPERLINK(\"x\",\"y\")"),
        "\u{feff}\"'=HYPERLINK(\"\"x\"\",\"\"y\"\")\"\r\n"
    );
}

#[test]
fn leaves_the_same_characters_alone_further_in() {
    assert_eq!(one("a=b-c+d@e"), "\u{feff}a=b-c+d@e\r\n");
}
