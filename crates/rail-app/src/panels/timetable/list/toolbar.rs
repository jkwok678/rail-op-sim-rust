//! Cut, copy, paste and the two moves.

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_core::{map::RailMap, timetable::MoveDirection};
use rail_editor::timetable::TimetableEditor;
use rail_session::shortcuts::ShortcutId;

use super::ServiceList;
use crate::platform;

impl ServiceList {
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let bar = self.timetable.read(cx).service_toolbar();
        let (noun, paste_noun) = (bar.noun, bar.paste_noun);
        let no_move = bar.sorted.then(|| {
            let things = if noun == "comment" {
                "Comments"
            } else {
                "Services"
            };
            format!("{things} can only be moved in timetable order")
        });
        let button = |id: &'static str,
                      icon: Lucide,
                      label: String,
                      shortcut: ShortcutId,
                      enabled: bool,
                      reason: Option<&String>,
                      edit: fn(&mut TimetableEditor, Option<&RailMap>)| {
            let tip = reason.cloned().unwrap_or_else(|| {
                let key = shortcut.shortcut().display(platform::IS_MAC);
                format!("{label} ({key})")
            });
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .accessibility_label(label)
                .tooltip(tip)
                .disabled(!enabled)
                .on_click(cx.listener(move |this, _, _, cx| this.edit(cx, edit)))
        };
        div()
            .flex_none()
            .flex()
            .p_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(button(
                "cut",
                Lucide::Scissors,
                format!("Cut {noun}"),
                ShortcutId::Cut,
                bar.can_copy,
                None,
                TimetableEditor::cut_entry,
            ))
            .child(button(
                "copy",
                Lucide::Copy,
                format!("Copy {noun}"),
                ShortcutId::Copy,
                bar.can_copy,
                None,
                |timetable, _| timetable.copy_entry(),
            ))
            .child(button(
                "paste",
                Lucide::Clipboard,
                format!("Paste {paste_noun}"),
                ShortcutId::Paste,
                bar.can_paste,
                None,
                TimetableEditor::paste_entry,
            ))
            .child(button(
                "move-up",
                Lucide::ArrowUp,
                format!("Move {noun} up"),
                ShortcutId::MoveServiceUp,
                bar.can_move_up,
                no_move.as_ref(),
                |timetable, map| timetable.move_entry(MoveDirection::Up, map),
            ))
            .child(button(
                "move-down",
                Lucide::ArrowDown,
                format!("Move {noun} down"),
                ShortcutId::MoveServiceDown,
                bar.can_move_down,
                no_move.as_ref(),
                |timetable, map| timetable.move_entry(MoveDirection::Down, map),
            ))
    }
}
