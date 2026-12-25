use rail_sim::types::{RunState, SimMessage};
use rail_sim::view_types::SimView;

use super::*;
use crate::test_fixtures::sim_view;

#[test]
fn says_the_clock_has_stopped_once_it_has_started() {
    let view = |run| SimView {
        run,
        message: Some(SimMessage {
            id: 3,
            text: "Hello".to_owned(),
        }),
        ..sim_view()
    };
    let title = |run| message_dialog(Some(&view(run))).map(|dialog| dialog.title);
    assert_eq!(title(RunState::Prestart), Some("Message"));
    assert_eq!(title(RunState::Paused), Some("The clock has stopped"));
    assert_eq!(message_dialog(Some(&sim_view())), None);
}
