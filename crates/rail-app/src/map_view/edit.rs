//! The map while a railway is edited: what follows the editor, and what the pointer and Space tell it.

use std::{collections::BTreeMap, sync::Arc};

use gpui_kit::{Context, CursorStyle, Entity, KeystrokeEvent, Pixels, Point, Subscription, Window};
use rail_core::{
    map::{HomeView, MapArea, RailMap, TextId},
    timetable::Cell,
};
use rail_editor::{
    Editor,
    heatmap::{HeatmapKind, heat_rails},
    marks::{Leg, StandingMarks},
    pointer::{Button, Cursor, GridPoint, Pointer, Release},
    tools::Tool,
};
use rail_session::operate_geometry::{Point as WorldPoint, seg_path};
use rail_sim::view_types::ViewSeg;

use super::{MapView, pointer::is_drag};
use crate::{
    camera::{CELL_SIZE, Camera, FIT_PADDING},
    piece_art::PieceArt,
    scene::MapScene,
    scene_builder,
};

pub(super) struct Edit {
    pub(super) editor: Entity<Editor>,
    pieces: PieceArt,
    /// The editor's revision that the scene was laid out from.
    seen: u64,
    key: Option<MarksKey>,
    pub(super) standing: Standing,
    /// The held piece as a scene, by the map it was laid out from.
    held: Option<(Arc<RailMap>, Arc<MapScene>)>,
    _observed: Subscription,
    _keys: Subscription,
}

/// What the standing marks depend on.
#[derive(PartialEq)]
struct MarksKey {
    revision: u64,
    tool: Tool,
    links: bool,
    directions: bool,
    heatmap: Option<HeatmapKind>,
    red_high: bool,
}

/// The standing marks, in the shape a frame paints them.
#[derive(Default)]
pub(super) struct Standing {
    pub(super) links: Vec<(Cell, u32)>,
    pub(super) link_lines: Vec<(Cell, Cell)>,
    pub(super) directions: Vec<(Leg, bool)>,
    /// The tint of a cell's art, by its place in the scene.
    pub(super) tints: BTreeMap<usize, u32>,
    /// Rails of one colour that are painted one after another.
    pub(super) heat: Vec<(u32, Vec<Vec<WorldPoint>>)>,
    /// How many times the marks were asked for.
    pub(super) asked: u64,
}

/// Where a label was last painted, in world pixels, for the editor to be told what is under the pointer.
#[derive(Clone, Copy)]
pub(super) struct LabelBox {
    pub(super) id: TextId,
    pub(super) left: f64,
    pub(super) middle: f64,
    pub(super) width: f64,
    pub(super) half_height: f64,
}

/// What a move of the pointer can change on screen.
fn shown(editor: &Editor) -> impl PartialEq + use<> {
    (
        editor.gesture_marks(),
        editor.cursor(),
        editor
            .held
            .as_ref()
            .map(|held| (Arc::as_ptr(&held.map), held.at, held.replaced)),
        editor.selected_area,
        editor.selected_element,
        editor.revision(),
    )
}

fn standing(editor: &Editor, scene: &MapScene, red_high: bool) -> Standing {
    let StandingMarks {
        links,
        link_lines,
        directions,
        track_tints,
    } = editor.standing_marks();
    let tints = track_tints
        .into_iter()
        .filter_map(|(cell, tint)| Some((scene.tracks.get(&(cell.gx, cell.gy))?.base?, tint)))
        .collect();
    let mut heat: Vec<(u32, Vec<Vec<WorldPoint>>)> = Vec::new();
    if let Some(kind) = editor.heatmap {
        for rail in heat_rails(editor.map(), kind, red_high) {
            let path = seg_path(&ViewSeg {
                gx: rail.cell.gx,
                gy: rail.cell.gy,
                entry: rail.entry,
                exit: rail.exit,
                from: 0.0,
                to: 1.0,
            });
            match heat.last_mut() {
                Some((colour, paths)) if *colour == rail.colour => paths.push(path),
                _ => heat.push((rail.colour, vec![path])),
            }
        }
    }
    Standing {
        links,
        link_lines,
        directions,
        tints,
        heat,
        asked: 0,
    }
}

impl MapView {
    /// Shows the editor's railway from now on, and hands it the pointer.
    pub fn edit(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) {
        // why: the art is all there, or the map could not have been drawn at all.
        let Ok(pieces) = PieceArt::new(&self.art) else {
            return;
        };
        let observed = cx.observe(&editor, |this, _, cx| this.editor_changed(cx));
        let map = cx.weak_entity();
        let app: &mut gpui_kit::App = cx;
        let keys = app.intercept_keystrokes(move |event, window, cx| {
            // why: fails only once the map has gone.
            let _ = map.update(cx, |this, cx| this.take_space(event, window, cx));
        });
        let scene = Arc::new(scene_builder::from_map(&pieces, editor.read(cx).map()));
        let seen = editor.read(cx).revision();
        self.edit = Some(Edit {
            editor,
            pieces,
            seen,
            key: None,
            standing: Standing::default(),
            held: None,
            _observed: observed,
            _keys: keys,
        });
        self.replace_scene(scene);
        cx.notify();
    }

    /// Whether the editor's tools are what the pointer works.
    pub(super) fn editable(&self, cx: &gpui_kit::App) -> bool {
        self.edit
            .as_ref()
            .is_some_and(|edit| edit.editor.read(cx).editable())
    }

    /// The pointer's shape while the railway can be edited or a cell is picked;
    /// otherwise the map keeps its own.
    pub fn cursor(&self, cx: &gpui_kit::App) -> Option<CursorStyle> {
        if self.picking {
            return Some(CursorStyle::Crosshair);
        }
        let editor = self.edit.as_ref()?.editor.read(cx);
        if !editor.editable() {
            return None;
        }
        Some(if self.press.is_some_and(|press| press.panning) {
            CursorStyle::ClosedHand
        } else if self.space {
            CursorStyle::OpenHand
        } else {
            match editor.cursor() {
                Cursor::Arrow => CursorStyle::Arrow,
                Cursor::Crosshair => CursorStyle::Crosshair,
                Cursor::Pointer => CursorStyle::PointingHand,
                Cursor::Text => CursorStyle::IBeam,
                // why: there is no four-way arrow to be had, and a hand says "take hold".
                Cursor::Move => CursorStyle::OpenHand,
            }
        })
    }

    fn editor_changed(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = &self.edit else {
            return;
        };
        let editor = edit.editor.read(cx);
        let revision = editor.revision();
        if revision != edit.seen {
            let scene = Arc::new(scene_builder::from_map(&edit.pieces, editor.map()));
            if let Some(edit) = &mut self.edit {
                edit.seen = revision;
            }
            self.replace_scene(scene);
            self.rehover(cx);
        }
        if !self.editable(cx) {
            self.space = false;
            if self.press.is_some_and(|press| press.editing) {
                self.press = None;
            }
        }
        self.refresh_marks(cx);
        cx.notify();
    }

    /// Asks for the standing marks again if anything they depend on has changed.
    pub(super) fn refresh_marks(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.edit else {
            return;
        };
        let editor = edit.editor.read(cx);
        let key = MarksKey {
            revision: editor.revision(),
            tool: editor.tool(),
            links: editor.shows_links(),
            directions: editor.shows_directions(),
            heatmap: editor.heatmap,
            red_high: self.heatmap_red_high,
        };
        if edit.key.as_ref() != Some(&key) {
            let asked = edit.standing.asked + 1;
            edit.standing = Standing {
                asked,
                ..standing(editor, &self.scene, self.heatmap_red_high)
            };
            edit.key = Some(key);
        }
    }

    /// The scene was replaced from outside, and the tints name cells by their place in it.
    pub(super) fn forget_marks(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = &mut self.edit {
            edit.key = None;
        }
        self.refresh_marks(cx);
    }

    /// How many times the standing marks have been asked for, which a moving pointer must not add to.
    pub fn marks_asked(&self) -> u64 {
        self.edit.as_ref().map_or(0, |edit| edit.standing.asked)
    }

    /// The held piece laid out, and where its bottom left cell is.
    pub(super) fn held_scene(&mut self, cx: &gpui_kit::App) -> Option<(Arc<MapScene>, Cell)> {
        let edit = self.edit.as_mut()?;
        let Some(held) = &edit.editor.read(cx).held else {
            edit.held = None;
            return None;
        };
        let scene = match &edit.held {
            Some((map, scene)) if Arc::ptr_eq(map, &held.map) => scene.clone(),
            _ => {
                let scene = Arc::new(scene_builder::from_map(&edit.pieces, &held.map));
                edit.held = Some((held.map.clone(), scene.clone()));
                scene
            }
        };
        Some((scene, held.at))
    }

    pub(super) fn ghost_art(&self, piece: rail_editor::pieces::Piece) -> Option<crate::art::ArtId> {
        self.edit.as_ref()?.pieces.ghost(piece)
    }

    /// The usual art of the track in a cell, as if it were named and paired.
    pub(super) fn set_art(&self, cell: Cell, cx: &gpui_kit::App) -> Option<crate::art::ArtId> {
        let edit = self.edit.as_ref()?;
        let track = edit.editor.read(cx).map().track_at(cell.gx, cell.gy)?;
        let flags = crate::piece_art::PieceFlags {
            named: true,
            linked: true,
        };
        edit.pieces.track(track.data(), flags).base
    }

    /// What "set home" stores: the cells that show now, less the margin that framing leaves.
    pub fn visible_home(&self) -> Option<HomeView> {
        let viewport = self.viewport();
        if viewport.x.min(viewport.y) <= FIT_PADDING * 2.0 {
            return None;
        }
        let inset = crate::camera::vec2(FIT_PADDING, FIT_PADDING);
        let far = crate::camera::vec2(viewport.x - FIT_PADDING, viewport.y - FIT_PADDING);
        let near = self.camera.screen_to_world(inset);
        let far = self.camera.screen_to_world(far);
        Some(HomeView {
            left: near.x / CELL_SIZE,
            bottom: -far.y / CELL_SIZE,
            right: far.x / CELL_SIZE,
            top: -near.y / CELL_SIZE,
        })
    }

    pub fn set_grid(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.grid != shown {
            self.grid = shown;
            cx.notify();
        }
    }

    pub fn set_heatmap_red_high(&mut self, red_high: bool, cx: &mut Context<Self>) {
        if self.heatmap_red_high != red_high {
            self.heatmap_red_high = red_high;
            self.refresh_marks(cx);
            cx.notify();
        }
    }

    fn label_under(&self, world: crate::camera::Vec2) -> Option<TextId> {
        // why: later labels are drawn over earlier ones.
        self.label_boxes
            .iter()
            .rev()
            .find(|label| {
                world.x >= label.left
                    && world.x <= label.left + label.width
                    && (world.y - label.middle).abs() <= label.half_height
            })
            .map(|label| label.id)
    }

    fn pointer_at(&self, button: Button, position: Point<Pixels>) -> Pointer {
        let local = self.local(position);
        let world = self.camera.screen_to_world(local);
        let (gx, gy) = self.camera.cell_at(local);
        Pointer {
            button,
            cell: Cell { gx, gy },
            at: GridPoint {
                x: world.x / CELL_SIZE,
                y: -world.y / CELL_SIZE,
            },
            text: self.label_under(world),
            dragged: self
                .press
                .is_some_and(|press| is_drag(press.from, position)),
        }
    }

    /// Tells the editor where the pointer is, and says whether its tool is dragging.
    pub(super) fn tell_move(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let button = self.press.map_or(Button::Primary, |press| press.button());
        let pointer = self.pointer_at(button, position);
        let Some(edit) = &self.edit else {
            return false;
        };
        edit.editor.update(cx, |editor, cx| {
            let before = shown(editor);
            let holds = editor.pointer_move(pointer);
            if shown(editor) != before {
                cx.notify();
            }
            holds
        })
    }

    pub(super) fn tell_down(
        &mut self,
        button: Button,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let pointer = self.pointer_at(button, position);
        if let Some(edit) = &self.edit {
            edit.editor.update(cx, |editor, cx| {
                editor.pointer_down(pointer);
                cx.notify();
            });
        }
    }

    pub(super) fn tell_up(
        &mut self,
        button: Button,
        position: Point<Pixels>,
        how: Release,
        cx: &mut Context<Self>,
    ) {
        let pointer = self.pointer_at(button, position);
        if let Some(edit) = &self.edit {
            edit.editor.update(cx, |editor, cx| {
                editor.pointer_up(pointer, how);
                cx.notify();
            });
        }
    }

    pub(super) fn tell_left(&mut self, cx: &mut Context<Self>) {
        if !self.editable(cx) {
            return;
        }
        if let Some(edit) = &self.edit {
            edit.editor.update(cx, |editor, cx| {
                let before = shown(editor);
                editor.pointer_left();
                if shown(editor) != before {
                    cx.notify();
                }
            });
        }
    }

    /// why: the view can move under a pointer that has not, which puts another cell under it.
    pub(super) fn follow_camera(&mut self, cx: &mut Context<Self>) {
        let told: Option<Camera> = self.told.replace(self.camera);
        let moved = told.is_some_and(|camera| camera != self.camera);
        if !moved || self.press.is_some_and(|press| press.panning) {
            return;
        }
        if self.pointer.is_some() && self.editable(cx) {
            let map = cx.weak_entity();
            // why: after the frame, which is being painted now.
            cx.defer(move |cx| {
                // why: fails only once the map has gone.
                let _ = map.update(cx, |this, cx| {
                    if let Some(position) = this.pointer {
                        this.tell_move(position, cx);
                    }
                });
            });
        }
    }

    /// Takes Space for dragging the map, unless it is wanted for typing.
    fn take_space(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "space"
            || event.keystroke.modifiers.modified()
            || self.window != Some(window.window_handle())
        {
            return;
        }
        if !self.space {
            let typing = event
                .context_stack
                .iter()
                .any(|context| context.contains("Input"));
            // why: away from the map Space still presses the button that has the focus.
            if typing || self.pointer.is_none() || !self.editable(cx) {
                return;
            }
            self.space = true;
            // why: the key's release is only sent to what has the focus.
            if let Some(focus) = self.focus.clone() {
                window.focus(&focus, cx);
            }
            cx.notify();
        }
        // why: a held key repeats, and nothing else should hear it.
        cx.stop_propagation();
    }

    pub(super) fn release_space(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.space) {
            cx.notify();
        }
    }

    /// Listens for what can end a held Space unseen, which needs the window.
    pub(super) fn watch_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window = Some(window.window_handle());
        let Some(focus) = self.focus.clone().filter(|_| self.watches.is_empty()) else {
            return;
        };
        self.watches = vec![
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.release_space(cx);
                }
            }),
            cx.on_blur(&focus, window, |this, _, cx| this.release_space(cx)),
        ];
    }

    /// The area cells of `area` on screen, edges included.
    pub(super) fn area_edges(area: MapArea) -> [WorldPoint; 2] {
        [
            WorldPoint {
                x: (f64::from(area.left) - 0.5) * CELL_SIZE,
                y: (-f64::from(area.top) - 0.5) * CELL_SIZE,
            },
            WorldPoint {
                x: (f64::from(area.right) + 0.5) * CELL_SIZE,
                y: (-f64::from(area.bottom) + 0.5) * CELL_SIZE,
            },
        ]
    }
}
