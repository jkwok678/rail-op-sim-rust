use super::*;

#[test]
fn spells_each_value_as_the_file_does() {
    assert_eq!(ParapetType::Parapet1.as_str(), "PARAPET1");
    assert_eq!(ParapetType::Parapet28.as_str(), "PARAPET28");
    assert_eq!(StraightType::StraightRightUp.as_str(), "STRAIGHTRIGHTUP");
    assert_eq!(DirectedType::DirectedLeftDown.as_str(), "DIRECTEDLEFTDOWN");
    assert_eq!(CurvedType::TightCurve1.as_str(), "TIGHTCURVE1");
    assert_eq!(CurvedType::Curve8.as_str(), "CURVE8");
    assert_eq!(LinkedType::LinkRightDown.as_str(), "LINKRIGHTDOWN");
    assert_eq!(SwitchType::SwitchSplit1.as_str(), "SWITCHSPLIT1");
    assert_eq!(SwitchType::Switch16.as_str(), "SWITCH16");
    assert_eq!(
        Platform::ALL.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        ["LEFT", "RIGHT", "UP", "DOWN"]
    );
}

#[test]
fn reads_back_what_it_writes() {
    for &value in SwitchType::ALL {
        assert_eq!(value.as_str().parse(), Ok(value));
        assert_eq!(value.to_string(), value.as_str());
    }
    assert!("SWITCH17".parse::<SwitchType>().is_err());
    assert!("switch1".parse::<SwitchType>().is_err());
}
