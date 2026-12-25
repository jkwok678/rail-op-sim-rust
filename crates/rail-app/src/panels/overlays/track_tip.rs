//! What is said about the track under the pointer while there is no session.

use gpui_kit::{prelude::*, *};
use rail_session::hover::{HoverSwitches, hover_at};

use super::tooltips::{Side, below, place, track};
use crate::{
    map_view::{Hover, MapEvent, MapView},
    shell::AppModel,
};

pub struct TrackTip {
    map: Entity<MapView>,
    app: Entity<AppModel>,
    hover: Option<Hover>,
    pointer: Point<Pixels>,
}

impl TrackTip {
    pub fn new(map: Entity<MapView>, app: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&map, |this, _, event, cx| {
            if let MapEvent::Hovered(hover) = event {
                this.hover = *hover;
                if let Some(hover) = hover {
                    this.pointer = hover.position;
                }
                cx.notify();
            }
        })
        .detach();
        Self {
            map,
            app,
            hover: None,
            pointer: Point::default(),
        }
    }

    fn tooltip(&self, cx: &App) -> Option<AnyElement> {
        let hover = self.hover?;
        let app = self.app.read(cx);
        let switches = HoverSwitches {
            track_info: app.settings().show_track_info,
            train_info: false,
            train_timetable: false,
        };
        let cell = hover.cell;
        let info = hover_at(
            app.editor().read(cx).map(),
            None,
            &Default::default(),
            switches,
            cell.gx,
            cell.gy,
        )
        .track?;
        let body = track(&info, cell.gx, cell.gy, cx);
        let map = self.map.read(cx).bounds();
        Some(place(Side::Below, below(self.pointer), map, body))
    }
}

impl Render for TrackTip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        // why: a canvas hears the pointer move without taking the mouse from the map.
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        this.update(cx, |this, cx| {
                            if this.hover.is_some() && this.pointer != event.position {
                                this.pointer = event.position;
                                cx.notify();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full();
        div()
            .size_full()
            .relative()
            .child(follow)
            .children(self.tooltip(cx))
    }
}
