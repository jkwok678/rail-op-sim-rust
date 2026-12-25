//! The timetable editor's list of services and comments, used as a person uses it.

#![cfg(test)]

mod common;

use std::sync::Arc;

use common::{click, frame, has, start};
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, ParentElement as _, Pixels,
    Render, ScrollDelta, Styled as _, TestAppContext, VisualTestContext, Window, base, div, point,
    px, test::TestWindowExt as _,
};
use rail_app::{panels::timetable::list::ServiceList, platform};
use rail_core::{map::RailMap, timetable::Timetable};
use rail_editor::{Editor, timetable::TimetableEditor};
use rail_session::shortcuts::ShortcutId;

const SERVICES: &str = r#"
version: 1
title: Weekday
startTime: 18000
services:
  - ref: 1A01
    description: Ashfield to Barton
    actions:
      - { kind: startNew, time: 21600, rear: { gx: 0, gy: 0 }, front: { gx: 1, gy: 0 } }
      - { kind: stop, location: Ashfield, depart: 21660 }
      - { kind: pass, time: 22200, location: Barton }
      - { kind: finishRemainHere }
  - ref: 2B01
    actions:
      - { kind: startNewService, time: 25200, fromRef: 9Z99 }
      - { kind: finishRemainHere }
  - ref: 3C01
    actions: []
"#;

const LEA_VALLEY: &str = include_str!("../../../test-data/Lea Valley Lines 2022.timetable.yaml");

/// Gives the list the height a panel would, from the first frame.
struct Panel(Entity<ServiceList>);

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(600.)).h(px(500.)).child(self.0.clone())
    }
}

struct Opened<'a> {
    timetable: Entity<TimetableEditor>,
    cx: &'a mut VisualTestContext,
}

fn parsed(yaml: &str) -> Timetable {
    Timetable::from_yaml(yaml).unwrap()
}

fn with_comment(text: &str, above: usize) -> Timetable {
    let mut timetable = parsed(SERVICES);
    timetable
        .comments
        .push(rail_core::timetable::TimetableComment {
            text: text.to_owned(),
            above,
        });
    timetable
}

fn open(timetable: Timetable, cx: &mut TestAppContext) -> Opened<'_> {
    open_at(timetable, None, cx)
}

fn open_at(timetable: Timetable, at: Option<String>, cx: &mut TestAppContext) -> Opened<'_> {
    start(cx);
    let built = std::rc::Rc::new(std::cell::RefCell::new(None));
    let out = built.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let railway = cx.new(|_| Editor::new(Arc::new(RailMap::default())));
        let document = cx.new(|_| {
            let mut document = TimetableEditor::default();
            document.load(Arc::new(timetable), None);
            if let Some(reference) = &at {
                document.select_service(Some(reference), None);
            }
            document
        });
        let list = cx.new(|cx| ServiceList::new(document.clone(), railway, window, cx));
        *out.borrow_mut() = Some(document);
        let panel = cx.new(|_| Panel(list));
        base::Root::new(panel, window, cx)
    });
    let timetable = built.borrow_mut().take().unwrap();
    cx.update(|window, _| window.activate_window());
    frame(cx);
    Opened { timetable, cx }
}

impl Opened<'_> {
    fn click(&mut self, id: &str) {
        click(id.to_owned(), self.cx);
    }

    /// Its button shows only on the row the pointer is over.
    fn delete(&mut self, row: &str) {
        let button = format!("delete-{row}");
        let row = gpui_kit::SharedString::from(row.to_owned());
        self.cx.update(|window, cx| window.hover(row, cx));
        frame(self.cx);
        self.click(&button);
    }

    fn has(&mut self, id: &str) -> bool {
        has(id.to_owned(), self.cx)
    }

    fn change(&mut self, act: impl FnOnce(&mut TimetableEditor)) {
        self.cx.update(|_, cx| {
            self.timetable.update(cx, |timetable, cx| {
                act(timetable);
                cx.notify();
            });
        });
        frame(self.cx);
    }

    fn read<T>(&mut self, read: impl FnOnce(&TimetableEditor) -> T) -> T {
        self.cx.read(|cx| read(self.timetable.read(cx)))
    }

    fn refs(&mut self) -> Vec<String> {
        self.read(|t| {
            t.timetable()
                .services
                .iter()
                .map(|s| s.reference.clone())
                .collect()
        })
    }

    fn comments(&mut self) -> Vec<(String, usize)> {
        self.read(|t| {
            t.timetable()
                .comments
                .iter()
                .map(|c| (c.text.clone(), c.above))
                .collect()
        })
    }

    fn selected(&mut self) -> Option<String> {
        self.read(|t| t.selected_ref().map(str::to_owned))
    }

    fn label(&mut self, id: &str) -> String {
        let id = id.to_owned();
        self.cx.update(|window, _| {
            window
                .find(gpui_kit::SharedString::from(id))
                .label()
                .unwrap_or_default()
                .to_owned()
        })
    }

    fn tooltip(&mut self, id: &'static str) -> String {
        self.cx
            .update(|window, _| window.find(id).description().unwrap_or_default().to_owned())
    }

    fn disabled(&mut self, id: &'static str) -> bool {
        self.cx
            .update(|window, _| window.find(id).disabled() == Some(true))
    }

    fn pressed(&mut self, id: &str) -> bool {
        let id = gpui_kit::SharedString::from(id.to_owned());
        self.cx
            .update(|window, _| window.find(id).selected() == Some(true))
    }

    fn bounds(&mut self, id: &str) -> Bounds<Pixels> {
        let id = gpui_kit::SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).bounds())
    }

    /// Whether a row is inside the list's window onto its rows.
    fn in_view(&mut self, id: &str) -> bool {
        if !self.has(id) {
            return false;
        }
        let row = self.bounds(id);
        let above = self.bounds("service-order");
        let below = self.bounds("add-service");
        row.top() >= above.bottom() && row.bottom() <= below.top()
    }

    fn sort_down(&mut self, steps: usize) {
        self.click("service-order");
        for _ in 0..steps {
            self.cx.simulate_keystrokes("down");
            frame(self.cx);
        }
        self.cx.simulate_keystrokes("enter");
        frame(self.cx);
    }

    /// The row ids from the top of the list down.
    fn shown(&mut self, ids: &[&str]) -> Vec<String> {
        let mut placed: Vec<(f32, String)> = ids
            .iter()
            .map(|id| (f32::from(self.bounds(id).top()), (*id).to_owned()))
            .collect();
        placed.sort_by(|a, b| a.0.total_cmp(&b.0));
        placed.into_iter().map(|(_, id)| id).collect()
    }
}

#[gpui_kit::test]
fn each_service_is_summarised_with_its_errors(cx: &mut TestAppContext) {
    let mut list = open(parsed(SERVICES), cx);
    assert_eq!(
        list.label("service-0"),
        "1A01 06:00 Ashfield \u{2192} Barton"
    );
    assert_eq!(list.label("service-1"), "2B01 07:00 \u{2014}");
    // 2B01 takes over from a service that does not exist.
    let title = list.label("errors-service-1");
    let errors = list.read(|t| {
        t.issues()
            .iter()
            .filter(|i| {
                i.service_ref.as_deref() == Some("2B01")
                    && i.severity == rail_core::timetable::Severity::Error
            })
            .count()
    });
    assert!(errors > 0);
    let noun = if errors == 1 { "problem" } else { "problems" };
    assert_eq!(title, format!("{errors} {noun}"));

    // the badges follow the issues
    assert!(list.has("errors-service-2"));
    list.change(|t| t.remove_service("3C01", None, None));
    assert!(!list.has("errors-service-2"));
    assert!(list.has("errors-service-1"));
}

#[gpui_kit::test]
fn rows_select_and_delete_and_the_buttons_add(cx: &mut TestAppContext) {
    let mut list = open(parsed(SERVICES), cx);
    assert!(list.pressed("service-0"));

    list.click("service-1");
    assert_eq!(list.selected().as_deref(), Some("2B01"));
    assert!(list.pressed("service-1") && !list.pressed("service-0"));

    list.delete("service-2");
    assert_eq!(list.refs(), ["1A01", "2B01"]);
    assert_eq!(list.selected().as_deref(), Some("2B01"));

    list.delete("service-1");
    assert_eq!(list.refs(), ["1A01"]);
    assert!(!list.has("service-1"));

    list.click("add-service");
    assert_eq!(list.refs().len(), 2);
    assert!(list.pressed("service-1") && list.in_view("service-1"));

    list.click("add-comment");
    assert_eq!(list.comments(), [(String::new(), 2)]);
    assert!(list.pressed("comment-0") && list.in_view("comment-0"));
    assert_eq!(list.label("comment-0"), "(empty comment)");
}

#[gpui_kit::test]
fn the_toolbar_cuts_copies_pastes_and_moves(cx: &mut TestAppContext) {
    let mut list = open(parsed(SERVICES), cx);
    list.change(|t| t.select_service(None, None));
    assert!(list.disabled("cut") && list.disabled("copy") && list.disabled("paste"));
    assert!(list.disabled("move-up") && list.disabled("move-down"));

    list.click("service-0");
    assert!(list.disabled("move-up"));
    list.click("move-down");
    assert_eq!(list.refs(), ["2B01", "1A01", "3C01"]);
    list.click("move-up");
    assert_eq!(list.refs(), ["1A01", "2B01", "3C01"]);
    list.click("copy");
    assert!(!list.disabled("paste"));
    list.click("paste");
    assert_eq!(list.refs(), ["1A01", "1A02", "2B01", "3C01"]);
    list.click("cut");
    assert_eq!(list.refs(), ["1A01", "2B01", "3C01"]);

    for (id, name, shortcut) in [
        ("cut", "Cut service", ShortcutId::Cut),
        ("copy", "Copy service", ShortcutId::Copy),
        ("paste", "Paste service", ShortcutId::Paste),
        ("move-up", "Move service up", ShortcutId::MoveServiceUp),
        (
            "move-down",
            "Move service down",
            ShortcutId::MoveServiceDown,
        ),
    ] {
        assert_eq!(list.label(id), name);
        let key = shortcut.shortcut().display(platform::IS_MAC);
        assert_eq!(list.tooltip(id), format!("{name} ({key})"));
    }
}

#[gpui_kit::test]
fn a_comment_is_copied_moved_cut_and_deleted(cx: &mut TestAppContext) {
    let mut list = open(with_comment("Down trains", 1), cx);
    list.click("comment-0");
    assert!(list.pressed("comment-0") && !list.pressed("service-0"));
    assert_eq!(list.selected(), None);
    assert_eq!(list.label("copy"), "Copy comment");
    list.click("copy");
    assert_eq!(list.label("paste"), "Paste comment");
    list.click("move-up");
    assert_eq!(list.comments(), [("Down trains".to_owned(), 0)]);
    assert!(list.disabled("move-up"));
    list.click("cut");
    assert!(list.comments().is_empty());
    list.click("paste");
    assert_eq!(list.label("delete-comment-0"), "Delete comment Down trains");
    list.delete("comment-0");
    assert!(list.comments().is_empty());
}

#[gpui_kit::test]
fn the_last_service_moves_past_a_heading_below_it(cx: &mut TestAppContext) {
    let mut list = open(with_comment("End", 3), cx);
    list.click("service-2");
    list.click("move-down");
    assert_eq!(list.comments(), [("End".to_owned(), 2)]);
    assert!(list.disabled("move-down"));
}

#[gpui_kit::test]
fn a_sorted_list_changes_only_what_is_shown_until_it_is_kept(cx: &mut TestAppContext) {
    let mut timetable = with_comment("Down trains", 2);
    timetable.services.reverse();
    let mut list = open(timetable, cx);
    assert!(!list.has("keep-order"));
    list.click("service-1");

    // by time
    list.sort_down(2);
    assert_eq!(
        list.read(TimetableEditor::service_order),
        rail_core::timetable::ServiceOrder::Time
    );
    let ids = ["service-0", "service-1", "service-2", "comment-0"];
    assert_eq!(
        list.shown(&ids),
        ["comment-0", "service-2", "service-1", "service-0"]
    );
    assert_eq!(list.refs(), ["3C01", "2B01", "1A01"]);
    assert!(list.disabled("move-up") && list.disabled("move-down"));
    assert_eq!(
        list.tooltip("move-up"),
        "Services can only be moved in timetable order"
    );
    assert_eq!(
        list.tooltip("move-down"),
        "Services can only be moved in timetable order"
    );
    list.click("comment-0");
    assert_eq!(
        list.tooltip("move-up"),
        "Comments can only be moved in timetable order"
    );
    assert_eq!(list.tooltip("keep-order"), "Make this the timetable order");

    list.click("keep-order");
    assert_eq!(list.refs(), ["1A01", "2B01", "3C01"]);
    assert!(!list.has("keep-order"));
    assert!(!list.disabled("move-down"));
}

#[gpui_kit::test]
fn a_sorted_row_deletes_its_own_service_and_timetable_order_returns(cx: &mut TestAppContext) {
    let mut timetable = parsed(SERVICES);
    timetable.services.reverse();
    let mut list = open(timetable, cx);
    // by reference: 1A01 is stored last
    list.sort_down(1);
    let ids = ["service-0", "service-1", "service-2"];
    assert_eq!(list.shown(&ids), ["service-2", "service-1", "service-0"]);
    list.delete("service-2");
    assert_eq!(list.refs(), ["3C01", "2B01"]);

    list.click("service-order");
    list.cx.simulate_keystrokes("up enter");
    frame(list.cx);
    assert!(!list.has("keep-order"));
    assert_eq!(list.shown(&ids[..2]), ["service-0", "service-1"]);
}

#[gpui_kit::test]
fn two_services_with_one_headcode_each_have_a_row(cx: &mut TestAppContext) {
    let mut timetable = parsed(SERVICES);
    timetable.services[1].reference = "1A01".to_owned();
    let mut list = open(timetable, cx);
    assert!(list.has("service-0") && list.has("service-1"));
    list.delete("service-1");
    assert_eq!(list.refs(), ["1A01", "3C01"]);
    assert_eq!(
        list.label("service-0"),
        "1A01 06:00 Ashfield \u{2192} Barton"
    );
}

#[gpui_kit::test]
fn long_names_leave_the_delete_button_and_badge_in_the_column(cx: &mut TestAppContext) {
    let long = "An extremely long name that cannot possibly fit ".repeat(8);
    let mut timetable = with_comment(&format!("{long}\n{long}"), 0);
    timetable.services[1].reference.clone_from(&long);
    timetable.services[1].description = Some(long.clone());
    timetable.services[0].reference = String::new();
    let mut list = open(timetable, cx);
    assert!(list.label("service-0").starts_with("(no headcode) "));

    let column = list.bounds("service-list");
    assert_eq!(column.size.width, px(192.));
    for id in ["errors-service-1", "delete-service-1", "delete-comment-0"] {
        let inner = list.bounds(id);
        assert!(inner.size.width > px(5.), "{id} is squashed");
        assert!(inner.left() >= column.left(), "{id}");
        assert!(inner.right() <= column.right(), "{id}");
    }
    let (row, comment) = (list.bounds("service-1"), list.bounds("comment-0"));
    assert_eq!(row.size.height, comment.size.height);
    assert!(row.right() <= list.bounds("errors-service-1").left());
}

#[gpui_kit::test]
fn a_long_timetable_builds_only_what_shows_and_scrolls_to_the_selection(cx: &mut TestAppContext) {
    let timetable = parsed(LEA_VALLEY);
    let count = timetable.services.len();
    let far = timetable.services[400].reference.clone();
    let mut list = open(timetable, cx);
    let built = |list: &mut Opened<'_>| {
        (0..count)
            .filter(|at| list.has(&format!("service-{at}")))
            .count()
    };
    let shown = built(&mut list);
    assert!(shown > 0 && shown < 40, "{shown} rows built");

    list.change(|t| t.select_service(Some(&far), None));
    assert!(list.in_view("service-400"));
    assert!(built(&mut list) < 40);

    // the player's own scrolling stays through edits that leave the selection alone
    let over = list.bounds("service-400").center();
    list.cx
        .simulate_mouse_move(over, None, Modifiers::default());
    list.cx.update(|window, cx| {
        window.scroll(
            "service-list",
            ScrollDelta::Pixels(point(px(0.), px(4000.))),
            cx,
        );
    });
    frame(list.cx);
    assert!(!list.in_view("service-400"));
    list.change(|t| {
        let first = t.timetable().services[0].reference.clone();
        t.set_description(&first, "Edited", None);
        t.select_action(Some(1));
    });
    assert!(!list.in_view("service-400"));

    // moved, so it is found again
    list.click("move-down");
    assert!(list.in_view("service-401"));

    list.click("add-comment");
    assert!(list.comments().iter().any(|(text, _)| text.is_empty()));
    let at = list.read(TimetableEditor::selected_comment).unwrap();
    assert!(list.in_view(&format!("comment-{at}")));
}

#[gpui_kit::test]
fn a_list_made_with_a_far_row_selected_opens_at_it(cx: &mut TestAppContext) {
    let timetable = parsed(LEA_VALLEY);
    let far = timetable.services[500].reference.clone();
    let mut list = open_at(timetable, Some(far), cx);
    assert!(list.in_view("service-500"));
}
