use crate::elements::{Font, Text};
use crate::error::RailwayError;

use super::font;

#[test]
fn a_text_stores_its_location_words_and_font() {
    let text = Text::new(10.0, 20.0, "Platform 1", font());
    assert_eq!((text.location_x(), text.location_y()), (10.0, 20.0));
    assert_eq!(text.readable_text(), "Platform 1");
    assert_eq!(text.font(), &font());
}

#[test]
fn a_text_is_12_high_with_a_box_to_match() {
    let text = Text::new(10.0, 20.0, "test", font());
    assert_eq!(text.font_size(), 12.0);
    assert_eq!((text.editable_x(), text.editable_y()), (22.0, 32.0));
}

#[test]
fn a_text_can_be_changed() {
    let mut text = Text::new(0.0, 0.0, "old", font());
    text.set_font_size(16.0);
    text.set_readable_text("new");
    text.set_font(Font::new("Helvetica", 14.0));
    text.set_editable_x(100.0);
    text.set_editable_y(200.0);
    text.set_location_x(3.0);
    text.set_location_y(4.0);
    assert_eq!(text.font_size(), 16.0);
    assert_eq!(text.readable_text(), "new");
    assert_eq!(text.font().family, "Helvetica");
    assert_eq!((text.editable_x(), text.editable_y()), (100.0, 200.0));
    assert_eq!((text.location_x(), text.location_y()), (3.0, 4.0));
}

#[test]
fn errors_say_where() {
    assert_eq!(
        RailwayError::ElementAlreadyExists { x: 5, y: 10 }.to_string(),
        "An element already exists at (5, 10)."
    );
    assert_eq!(
        RailwayError::ElementNotFound { x: 2, y: 8 }.to_string(),
        "No element found at (2, 8)."
    );
}

#[test]
fn errors_have_their_fixed_messages() {
    assert_eq!(
        RailwayError::TrackNotConnected.to_string(),
        "Not all tracks are connected."
    );
    assert_eq!(
        RailwayError::ZeroTrack.to_string(),
        "There are zero tracks stored."
    );
    assert_eq!(
        RailwayError::LinkedTrack("custom validation error".to_owned()).to_string(),
        "custom validation error"
    );
}
