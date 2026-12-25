//! A window holding just the timetable editor's detail column.

// why: each test file uses its own part of this.
#![allow(dead_code)]

#[path = "../common/mod.rs"]
pub mod common;

use std::{cell::RefCell, rc::Rc, sync::Arc};

pub use common::{click, documents, frame, has, start};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, Styled as _, TestAppContext, VisualTestContext, Window, base, div, px,
    test::TestWindowExt as _,
};
use rail_app::panels::timetable::detail::EntryDetail;
use rail_core::timetable::{Action, Timetable, location_names, parse_timetable};
use rail_editor::{Editor, timetable::TimetableEditor};
use serde_json::{Value, json};

pub const WIDTH: f32 = 350.;

struct Column {
    detail: Entity<EntryDetail>,
    height: Pixels,
}

impl Render for Column {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            div()
                .flex()
                .flex_col()
                .w(px(WIDTH))
                .h(self.height)
                // why: as the panel holds it, with whatever it shows below.
                .child(div().flex_1().min_h_0().child(self.detail.clone())),
        )
    }
}

pub struct Page<'a> {
    pub timetable: Entity<TimetableEditor>,
    pub railway: Entity<Editor>,
    /// Two of the railway's location names.
    pub places: [String; 2],
    pub cx: &'a mut VisualTestContext,
}

pub fn parse(document: Value) -> Arc<Timetable> {
    Arc::new(parse_timetable(document).unwrap())
}

pub fn places() -> [String; 2] {
    let names = location_names(&documents().railway);
    [names[0].clone(), names[1].clone()]
}

/// The cells a train of the scenario starts on.
pub fn start_cells() -> [Value; 2] {
    let timetable = documents().timetable;
    let (rear, front) = timetable
        .services
        .iter()
        .find_map(|service| match service.actions.first() {
            Some(Action::StartNew(start)) => Some((start.rear, start.front)),
            _ => None,
        })
        .unwrap();
    [rear, front].map(|cell| serde_json::to_value(cell).unwrap())
}

/// Three services: a full day, a follow-on of a service that is not there, and an empty one.
pub fn weekday() -> Value {
    let [a, b] = places();
    let [rear, front] = start_cells();
    json!({
        "version": 1,
        "title": "Weekday",
        "startTime": 18000,
        "services": [
            {
                "ref": "1A01",
                "description": "Ashfield to Barton",
                "train": {
                    "startSpeedKmh": 0, "maxSpeedKmh": 120, "massTonnes": 200,
                    "brakeForceTonnes": 100, "powerKw": 2000
                },
                "actions": [
                    { "kind": "startNew", "time": 21600,
                      "rear": rear, "front": front },
                    { "kind": "stop", "location": a, "depart": 21660 },
                    { "kind": "pass", "time": 22200, "location": b },
                    { "kind": "finishRemainHere" }
                ]
            },
            {
                "ref": "2B01",
                "actions": [
                    { "kind": "startNewService", "time": 25200, "fromRef": "9Z99" },
                    { "kind": "finishRemainHere" }
                ]
            },
            { "ref": "3C01", "actions": [] }
        ]
    })
}

pub fn open(document: Value, cx: &mut TestAppContext) -> Page<'_> {
    open_sized(document, 1000., cx)
}

pub fn open_sized(document: Value, height: f32, cx: &mut TestAppContext) -> Page<'_> {
    start(cx);
    let map = documents().railway;
    let railway = cx.new(|_| Editor::new(map.clone()));
    let timetable = cx.new(|_| {
        let mut editor = TimetableEditor::default();
        editor.load(parse(document), Some(&map));
        editor
    });
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let views = (timetable.clone(), railway.clone());
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let detail = cx.new(|cx| EntryDetail::new(views.0, views.1, window, cx));
        let column = cx.new(|_| Column {
            detail,
            height: px(height),
        });
        *out.borrow_mut() = Some(column.clone());
        base::Root::new(column, window, cx)
    });
    // why: a box is only told it has been left in the window in front.
    cx.update(|window, _| window.activate_window());
    frame(cx);
    Page {
        timetable,
        railway,
        places: places(),
        cx,
    }
}

impl Page<'_> {
    /// Changes the timetable as another view or a shortcut would.
    pub fn change(&mut self, act: impl FnOnce(&mut TimetableEditor)) {
        self.cx.update(|_, cx| {
            self.timetable.update(cx, |timetable, cx| {
                act(timetable);
                cx.notify();
            });
        });
        frame(self.cx);
    }

    pub fn select(&mut self, reference: &str, action: Option<usize>) {
        self.change(|t| t.select_service(Some(reference), action));
    }

    pub fn read<R>(&mut self, read: impl FnOnce(&TimetableEditor) -> R) -> R {
        self.cx.read(|cx| read(self.timetable.read(cx)))
    }

    /// The whole timetable as it would be saved.
    pub fn saved(&mut self) -> Value {
        self.read(|t| serde_json::to_value(t.timetable().as_ref()).unwrap())
    }

    pub fn service(&mut self, at: usize) -> Value {
        self.saved()["services"][at].clone()
    }

    pub fn action(&mut self, service: usize, at: usize) -> Value {
        self.service(service)["actions"][at].clone()
    }

    pub fn click(&mut self, id: &str) {
        click(id.to_owned(), self.cx);
    }

    pub fn has(&mut self, id: &str) -> bool {
        has(id.to_owned(), self.cx)
    }

    pub fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        frame(self.cx);
    }

    pub fn write(&mut self, text: &str) {
        self.cx.simulate_input(text);
        frame(self.cx);
    }

    /// Clears a box and types into it.
    pub fn replace(&mut self, id: &str, text: &str) {
        self.click(id);
        self.keys("cmd-a backspace");
        if !text.is_empty() {
            self.write(text);
        }
    }

    /// Picks from the list `id` by typing the option's name.
    pub fn choose(&mut self, id: &str, option: &str) {
        self.click(id);
        self.write(option);
        self.keys("down enter");
    }

    pub fn label(&mut self, id: &str) -> String {
        let id = SharedString::from(id.to_owned());
        self.cx
            .update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
    }

    /// The hint of a button.
    pub fn hint(&mut self, id: &str) -> String {
        let id = SharedString::from(id.to_owned());
        self.cx
            .update(|window, _| window.find(id).description().unwrap_or_default().to_owned())
    }

    pub fn disabled(&mut self, id: &str) -> bool {
        let id = SharedString::from(id.to_owned());
        self.cx
            .update(|window, _| window.find(id).disabled() == Some(true))
    }

    pub fn focused(&mut self, id: &str) -> bool {
        let id = SharedString::from(id.to_owned());
        self.cx
            .update(|window, _| window.find(id).focused() == Some(true))
    }

    pub fn bounds(&mut self, id: &str) -> gpui_kit::Bounds<Pixels> {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).bounds())
    }

    /// What the box `id` shows.
    pub fn value(&mut self, id: &str) -> String {
        self.click(id);
        self.keys("cmd-a cmd-c");
        let text = self
            .cx
            .read(|cx| cx.read_from_clipboard().and_then(|item| item.text()));
        text.unwrap_or_default()
    }
}
