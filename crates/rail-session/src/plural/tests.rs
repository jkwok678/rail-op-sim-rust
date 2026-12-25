use super::*;

#[test]
fn counts_one_and_many_with_thousands_separated() {
    assert_eq!(plural(1, "service"), "1 service");
    assert_eq!(plural(0, "service"), "0 services");
    assert_eq!(plural(999, "piece"), "999 pieces");
    assert_eq!(plural(1234, "piece"), "1,234 pieces");
    assert_eq!(plural(1_234_567, "piece"), "1,234,567 pieces");
}
