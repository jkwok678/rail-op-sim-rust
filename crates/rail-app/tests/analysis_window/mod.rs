//! A window with just the analysis and the two documents, and the fixtures shown in it.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, base, div, px, size,
    test::TestWindowExt as _,
};
use rail_app::panels::timetable::analysis::{AnalysisPanel, SaveAnalysis};
use rail_core::{
    elements::{Font, Text},
    enums::{BufferType, ExitType, StraightType},
    map::{NamedRef, RailMap, connectivity::set_preferred_directions_along_path},
    timetable::{Service, Timetable, create_empty_timetable, parse_sim_time},
    track::{Subtype, TrackData, TrackDataOptions},
};
use rail_editor::{Editor, timetable::TimetableEditor};
use serde_json::{Value, json};

use crate::common::{click, frame, has, start};

const CELL: i32 = 1;

fn put(map: &mut RailMap, gx: i32, gy: i32, token: char) {
    let subtype = match token {
        'X' if gx == 0 => Subtype::Exit(ExitType::ExitLeft),
        'X' => Subtype::Exit(ExitType::ExitRight),
        ']' => Subtype::Buffer(BufferType::BufferRight),
        _ => Subtype::Straight(StraightType::StraightH),
    };
    let options = TrackDataOptions {
        platform1: token == 'P',
        ..TrackDataOptions::default()
    };
    map.add_track(
        TrackData::with_options(subtype, options),
        gx * CELL,
        gy * CELL,
    )
    .unwrap();
}

fn name(map: &mut RailMap, gx: i32, gy: i32, name: &str) {
    let (x, y) = (gx * CELL, gy * CELL);
    let text = map.add_text(Text::new(
        f64::from(x),
        f64::from(y),
        name,
        Font::new("sans-serif", 12.0),
    ));
    let id = map.track_id_at(x, y).unwrap();
    assert!(map.set_name(NamedRef::Track(id), Some(text)));
}

fn direct(map: &mut RailMap, gy: i32, last: i32) {
    let at = |gx: i32| map.track_id_at(gx * CELL, gy * CELL).unwrap();
    let (first, last) = (at(0), at(last));
    set_preferred_directions_along_path(map, first, last).unwrap();
    set_preferred_directions_along_path(map, last, first).unwrap();
}

/// A line with a platform at Alpha, Beta and Gamma and buffers at the east end,
/// and a second line that gives Alpha another platform.
pub fn railway(beta: &str) -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(f64::from(CELL));
    for (gx, token) in (0..).zip("X-P-P-P]".chars()) {
        put(&mut map, gx, 0, token);
    }
    for (gx, token) in (0..).zip("X-P-X".chars()) {
        put(&mut map, gx, 1, token);
    }
    for (gx, gy, called) in [
        (2, 0, "Alpha"),
        (4, 0, beta),
        (6, 0, "Gamma"),
        (2, 1, "Alpha"),
    ] {
        name(&mut map, gx, gy, called);
    }
    direct(&mut map, 0, 7);
    direct(&mut map, 1, 4);
    map
}

pub fn t(time: &str) -> f64 {
    parse_sim_time(time).unwrap()
}

pub fn enters(time: &str, rear: i32, front: i32) -> Value {
    json!({ "kind": "startNew", "time": t(time),
        "rear": { "gx": rear, "gy": 0 }, "front": { "gx": front, "gy": 0 } })
}

pub fn calls(location: &str, arrive: &str, depart: &str) -> Value {
    json!({ "kind": "stop", "location": location, "arrive": t(arrive), "depart": t(depart) })
}

pub fn arrives(location: &str, time: &str) -> Value {
    json!({ "kind": "stop", "location": location, "arrive": t(time) })
}

pub fn stays() -> Value {
    json!({ "kind": "finishRemainHere" })
}

pub fn service(reference: &str, actions: &[Value]) -> Value {
    json!({ "ref": reference, "actions": actions, "train": { "startSpeedKmh": 50,
        "maxSpeedKmh": 100, "massTonnes": 100, "brakeForceTonnes": 50, "powerKw": 500 } })
}

pub fn timetable(services: &[Value]) -> Timetable {
    let services: Vec<Service> = serde_json::from_value(json!(services)).unwrap();
    Timetable {
        services,
        ..create_empty_timetable(t("05:00"))
    }
}

/// Two trains together at Alpha, which has room for both, and then at Beta, which has not.
pub fn together(beta: &str) -> Timetable {
    timetable(&[
        service(
            "1A01",
            &[
                enters("09:00", 0, 1),
                calls("Alpha", "10:00", "10:00"),
                calls(beta, "11:00", "11:05"),
                arrives("Gamma", "11:30"),
                stays(),
            ],
        ),
        service(
            "2B01",
            &[
                enters("09:10", 0, 1),
                calls("Alpha", "10:00", "10:00"),
                arrives(beta, "11:00"),
                stays(),
            ],
        ),
    ])
}

struct Host {
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
    analysis: Entity<AnalysisPanel>,
    saved: Vec<(String, String)>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = self.analysis.update(cx, |analysis, cx| analysis.button(cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex().child(button))
            .child(div().flex_1())
            .child(self.analysis.clone())
    }
}

pub struct Open<'a> {
    pub cx: &'a mut VisualTestContext,
    host: Entity<Host>,
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
}

pub fn open(
    map: RailMap,
    written: Timetable,
    (width, height): (f32, f32),
    cx: &mut TestAppContext,
) -> Open<'_> {
    start(cx);
    let map = Arc::new(map);
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let timetable = cx.new(|_| {
            let mut editor = TimetableEditor::default();
            editor.load(Arc::new(written), Some(&map));
            editor
        });
        let railway = cx.new(|_| Editor::new(map));
        let analysis =
            cx.new(|cx| AnalysisPanel::new(timetable.clone(), railway.clone(), window, cx));
        let host = cx.new(|cx| {
            cx.observe(&timetable, |_, _, cx| cx.notify()).detach();
            cx.observe(&railway, |_, _, cx| cx.notify()).detach();
            cx.subscribe(&analysis, |host: &mut Host, _, saved: &SaveAnalysis, _| {
                host.saved
                    .push((saved.file_name.clone(), saved.text.clone()));
            })
            .detach();
            Host {
                timetable,
                railway,
                analysis,
                saved: Vec::new(),
            }
        });
        *out.borrow_mut() = Some(host.clone());
        base::Root::new(host, window, cx)
    });
    let host = built.borrow_mut().take().unwrap();
    cx.simulate_resize(size(px(width), px(height)));
    cx.update(|window, _| window.activate_window());
    frame(cx);
    let (timetable, railway) = cx.read(|cx| {
        (
            host.read(cx).timetable.clone(),
            host.read(cx).railway.clone(),
        )
    });
    Open {
        cx,
        host,
        timetable,
        railway,
    }
}

/// The fixture, tall enough to show every row.
pub fn fixture(written: Timetable, cx: &mut TestAppContext) -> Open<'_> {
    open(railway("Beta"), written, (544., 2000.), cx)
}

impl Open<'_> {
    pub fn press(&mut self, id: &str) {
        click(leaked(id), self.cx);
    }

    pub fn has(&mut self, id: &str) -> bool {
        has(leaked(id), self.cx)
    }

    pub fn said(&mut self, id: &str) -> String {
        let id = leaked(id);
        self.cx
            .update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
    }

    /// The labels of the rows `section` shows, in order.
    pub fn rows(&mut self, section: &str) -> Vec<String> {
        (0..)
            .map(|at| format!("{section}-{at}"))
            .map_while(|id| {
                let id = leaked(&id);
                self.cx.update(|window, _| {
                    window
                        .try_find(id)
                        .map(|row| row.label().unwrap_or_default().to_owned())
                })
            })
            .collect()
    }

    pub fn disabled(&mut self, id: &str) -> (bool, String) {
        let id = leaked(id);
        self.cx.update(|window, _| {
            let button = window.find(id);
            (
                button.disabled() == Some(true),
                button.description().unwrap_or_default().to_owned(),
            )
        })
    }

    pub fn change(&mut self, act: impl FnOnce(&mut TimetableEditor, &RailMap)) {
        let map = self.cx.read(|cx| Arc::clone(self.railway.read(cx).map()));
        self.cx.update(|_, cx| {
            self.timetable.update(cx, |timetable, cx| {
                act(timetable, &map);
                cx.notify();
            });
        });
        frame(self.cx);
    }

    /// Another railway, with the timetable checked against it as the app does.
    pub fn reload_railway(&mut self, map: RailMap) {
        self.cx.update(|_, cx| {
            self.railway.update(cx, |railway, cx| {
                railway.load(Arc::new(map));
                cx.notify();
            });
        });
        self.change(|timetable, map| timetable.revalidate(Some(map)));
    }

    /// Puts `text` in a minutes box in one change.
    pub fn minutes(&mut self, check: &str, text: &str) {
        self.press(&format!("analysis-{check}-minutes"));
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        let keys = if text.is_empty() {
            "cmd-a backspace"
        } else {
            "cmd-a cmd-v"
        };
        self.cx.simulate_keystrokes(keys);
        frame(self.cx);
    }

    pub fn selected(&self) -> (Option<String>, Option<usize>) {
        self.cx.read(|cx| {
            let timetable = self.timetable.read(cx);
            (
                timetable.selected_ref().map(str::to_owned),
                timetable.selected_action(),
            )
        })
    }

    pub fn saved(&self) -> Vec<(String, String)> {
        self.cx.read(|cx| self.host.read(cx).saved.clone())
    }
}

pub fn leaked(id: &str) -> &'static str {
    Box::leak(id.to_owned().into_boxed_str())
}
