//! The railway being edited: the map, its history, the tool in hand and what is selected.

use std::sync::Arc;

use rail_core::{
    map::{
        HomeView, MapArea, RailMap,
        connectivity::{ConnectivityReport, connectivity_report},
    },
    timetable::Cell,
    track::SignalAspect,
};

use crate::{
    heatmap::HeatmapKind,
    history::History,
    pieces::{Piece, PieceKind},
    pointer::{Button, Cursor, Pointer, Release},
    tools::{
        Tool,
        add::Add,
        direction::Direction,
        link::Link,
        section::Section,
        select::{Held, Select},
        text::{Label, LabelKind},
    },
};

/// why: every whole step on the map is one cell, and a railway with any other step finds no neighbours.
const UNIT_GRID: f64 = 1.0;

/// Read the fields freely, but change them only through the methods.
#[derive(Debug, Clone)]
pub struct Editor {
    map: Arc<RailMap>,
    report: Arc<ConnectivityReport>,
    history: History,
    revision: u64,
    editable: bool,
    tool: Tool,
    /// Why the last thing asked for could not be done, until it is dismissed.
    pub problem: Option<String>,
    pub show_link_highlights: bool,
    pub show_directions: bool,
    /// On only while the section tool is, whose panel holds the buttons and the key.
    pub heatmap: Option<HeatmapKind>,
    /// The page of the palette, and the piece chosen from it.
    pub palette: Option<PieceKind>,
    pub piece: Option<Piece>,
    /// The aspect a signal is placed with.
    pub aspect: SignalAspect,
    pub selected_element: Option<Cell>,
    pub selected_area: Option<MapArea>,
    pub held: Option<Held>,
    pub section: Section,
    pub direction: Direction,
    pub label: Label,
    pub(crate) select: Select,
    pub(crate) add: Add,
    pub(crate) link: Link,
    /// The cell under the pointer, while it is over the map.
    pub(crate) pointer: Option<Cell>,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new(Arc::new(RailMap::new()))
    }
}

impl Editor {
    pub fn new(map: Arc<RailMap>) -> Self {
        let mut editor = Self {
            report: Arc::new(connectivity_report(&map)),
            map,
            history: History::default(),
            revision: 0,
            editable: true,
            tool: Tool::Select,
            problem: None,
            show_link_highlights: false,
            show_directions: false,
            heatmap: None,
            palette: None,
            piece: None,
            aspect: SignalAspect::FourAspect,
            selected_element: None,
            selected_area: None,
            held: None,
            section: Section::default(),
            direction: Direction::default(),
            label: Label::default(),
            select: Select::default(),
            add: Add::default(),
            link: Link::default(),
            pointer: None,
        };
        editor.keep_unit_grid();
        editor
    }

    fn keep_unit_grid(&mut self) {
        // why: new railways used to be saved with another step.
        if self.map.image_size() != UNIT_GRID {
            Arc::make_mut(&mut self.map).set_image_size(UNIT_GRID);
        }
    }

    pub fn map(&self) -> &Arc<RailMap> {
        &self.map
    }

    pub fn report(&self) -> &Arc<ConnectivityReport> {
        &self.report
    }

    /// Goes up with every change of the map, whether an edit, an undo or a load.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn editable(&self) -> bool {
        self.editable
    }

    /// why: outside railway mode the map is a read-only backdrop, and a press begun
    /// on an editable map must not finish on a read-only one.
    pub fn set_editable(&mut self, editable: bool) {
        if self.editable != editable {
            self.set_tool(Tool::Select);
            self.editable = editable;
        }
    }

    /// Replaces the railway. The steps that built the old one go with it.
    pub fn load(&mut self, map: Arc<RailMap>) {
        // why: each of these names a place or an element of the railway that is going.
        self.reset_gestures();
        self.selected_element = None;
        self.label.picture = None;
        self.label.pending = None;
        self.label.pending_name = None;
        self.section.tinted = false;
        self.map = map;
        self.keep_unit_grid();
        // why: undoing would show a map the user never had on screen.
        self.history.clear();
        self.changed();
    }

    fn changed(&mut self) {
        self.revision += 1;
        self.report = Arc::new(connectivity_report(&self.map));
        // why: the direction tool needs joined track, and an edit can break a join.
        if self.tool == Tool::Direction && !self.report.connected {
            self.set_tool(Tool::Select);
        }
        // why: an edit can take away the element whose panel is open.
        self.recheck_selection();
    }

    /// Makes one step of the history out of what `edit` changes.
    ///
    /// why: only an edit that changed something is a step, so a refused one is not undone.
    pub(crate) fn commit<R>(
        &mut self,
        label: impl Into<String>,
        edit: impl FnOnce(&mut RailMap) -> R,
    ) -> R {
        let (result, record) = Arc::make_mut(&mut self.map).recording(edit);
        if !record.is_empty() {
            self.history.push(label.into(), record);
            self.changed();
        }
        result
    }

    pub fn undo(&mut self) {
        self.step_history(true);
    }

    pub fn redo(&mut self) {
        self.step_history(false);
    }

    fn step_history(&mut self, back: bool) {
        let wanted = if back {
            self.history.undo_label()
        } else {
            self.history.redo_label()
        };
        if !self.editable || wanted.is_none() {
            return;
        }
        // why: a half-made gesture may still name an element that is about to go.
        self.reset_gestures();
        let map = Arc::make_mut(&mut self.map);
        if back {
            self.history.undo(|record| map.put_back(record));
        } else {
            self.history.redo(|record| map.put_back(record));
        }
        self.changed();
    }

    fn reset_gestures(&mut self) {
        self.reset_select();
        self.link = Link::default();
        // why: undo can remove track the section runs over, and the open form still holds the old values.
        self.clear_section();
        self.direction.start = None;
        self.direction.hint = None;
        self.direction.preview = None;
        self.label.drag = None;
        self.label.ghost_at = None;
    }

    /// Takes up a tool, which gives up whatever was half done with the last one.
    pub fn set_tool(&mut self, tool: Tool) {
        if tool == Tool::Direction && !self.report.connected {
            return;
        }
        if !self.editable && tool != Tool::Select {
            return;
        }
        self.reset_gestures();
        self.selected_element = None;
        self.selected_area = None;
        self.label = Label {
            step: self.label.step,
            ..Label::default()
        };
        // why: erasing should not still be armed when the direction tool is picked up again.
        self.direction = Direction::default();
        self.section.tinted = tool == Tool::Section;
        if tool != Tool::Section {
            self.heatmap = None;
        }
        // why: the palette's choice is kept only while its tool is in use.
        if tool != Tool::Add {
            self.palette = None;
            self.piece = None;
        }
        self.add = Add::default();
        self.tool = tool;
    }

    /// Turns to a page of the palette, or back to its first with `None`.
    pub fn choose_kind(&mut self, kind: Option<PieceKind>) {
        self.palette = kind;
        self.piece = None;
        self.aspect = SignalAspect::FourAspect;
    }

    pub fn choose_piece(&mut self, piece: Piece) {
        let piece = match piece {
            Piece::Track(subtype, _) => Piece::Track(subtype, self.aspect),
            other => other,
        };
        self.palette = Some(piece.kind());
        self.piece = Some(piece);
    }

    /// Changes the aspect that signals are placed with, the chosen one included.
    pub fn choose_aspect(&mut self, aspect: SignalAspect) {
        self.aspect = aspect;
        if let Some(Piece::Track(_, chosen)) = &mut self.piece {
            *chosen = aspect;
        }
    }

    pub fn toggle_heatmap(&mut self, kind: HeatmapKind) {
        self.heatmap = (self.heatmap != Some(kind)).then_some(kind);
    }

    pub fn set_home(&mut self, home: HomeView) {
        if self.editable {
            self.commit("Set home view", |map| map.set_home(Some(home)));
        }
    }

    pub fn shows_links(&self) -> bool {
        self.show_link_highlights || self.tool == Tool::Link
    }

    pub fn shows_directions(&self) -> bool {
        self.show_directions || self.tool == Tool::Direction
    }

    pub fn cursor(&self) -> Cursor {
        if !self.editable {
            return Cursor::Arrow;
        }
        match self.tool {
            Tool::Select => Cursor::Arrow,
            Tool::Add if self.piece.is_some() => Cursor::Crosshair,
            Tool::Add => Cursor::Arrow,
            Tool::Text if self.label.over_item => Cursor::Move,
            Tool::Text => match (self.label.kind, &self.label.picture) {
                (LabelKind::Text, _) => Cursor::Text,
                (LabelKind::Picture, Some(_)) => Cursor::Crosshair,
                (LabelKind::Picture, None) => Cursor::Arrow,
            },
            Tool::Link | Tool::Section | Tool::Direction => Cursor::Pointer,
        }
    }

    pub fn pointer_down(&mut self, p: Pointer) {
        self.pointer = Some(p.cell);
        if !self.editable {
            return;
        }
        match self.tool {
            Tool::Select => self.select_down(p),
            Tool::Text => self.text_down(p),
            Tool::Add | Tool::Link | Tool::Section | Tool::Direction => {}
        }
    }

    /// Whether the tool holds the pointer, in which case it drags and nothing is hovered.
    pub fn pointer_move(&mut self, p: Pointer) -> bool {
        self.pointer = Some(p.cell);
        if !self.editable {
            return false;
        }
        let holds = match self.tool {
            Tool::Select => self.select_move(p),
            Tool::Text => self.text_move(p),
            Tool::Add | Tool::Link | Tool::Section | Tool::Direction => false,
        };
        if !holds {
            match self.tool {
                Tool::Select => {}
                Tool::Add => self.add_preview(p),
                Tool::Text => self.text_preview(p),
                Tool::Link => self.link_preview(p),
                Tool::Section => self.section_preview(p),
                Tool::Direction => self.direction_preview(p),
            }
        }
        holds
    }

    pub fn pointer_up(&mut self, p: Pointer, how: Release) {
        if !self.editable {
            return;
        }
        let taken = match self.tool {
            Tool::Select => self.select_release(p, how),
            Tool::Text => self.text_release(p, how),
            Tool::Add | Tool::Link | Tool::Section | Tool::Direction => false,
        };
        if taken || how != Release::Click {
            return;
        }
        match (p.button, self.tool) {
            (Button::Primary, Tool::Select) => self.select_click(p),
            (Button::Primary, Tool::Add) => self.add_click(p),
            (Button::Primary, Tool::Text) => self.text_click(p),
            (Button::Primary, Tool::Link) => self.link_click(p),
            (Button::Primary, Tool::Section) => self.section_click(p),
            (Button::Primary, Tool::Direction) => self.direction_click(p),
            (Button::Secondary, Tool::Select) => self.select_right_click(),
            (Button::Secondary, Tool::Add) => self.add_right_click(p),
            (Button::Secondary, Tool::Text) => self.text_right_click(p),
            (Button::Secondary, Tool::Direction) => self.direction_right_click(p),
            (Button::Secondary, Tool::Link | Tool::Section) => {}
        }
    }

    /// The pointer has left the map. What is selected or held stays.
    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.add.hovered = None;
        self.link.hovered = None;
        self.section.preview = None;
        self.direction.preview = None;
        self.label.ghost_at = None;
        self.label.over_item = false;
        self.label.drag = None;
    }

    /// Backs out of one thing, the innermost first, and says whether there was any.
    pub fn escape(&mut self) -> bool {
        // why: an open dialog is closed alone, or the work beneath it would be undone unseen.
        if self.label.pending.is_some() || self.label.pending_name.is_some() {
            self.label.pending = None;
            self.label.pending_name = None;
        } else if self.held.is_some() {
            // why: before the selection, which stays for another try.
            self.drop_piece();
        } else if self.label.picture.is_some() {
            self.set_picture(None);
        } else if self.section.start.is_some() {
            self.clear_section();
        } else if self.selected_element.is_some() || self.selected_area.is_some() {
            self.selected_element = None;
            // why: a drag under way would bring the area back on its next move.
            if self.selected_area.take().is_some() {
                self.select.drag = None;
            }
        } else if self.direction.start.is_some() {
            self.direction.start = None;
            self.direction.hint = None;
            self.direction.preview = None;
        } else if self.tool == Tool::Add && self.palette.is_some() {
            self.choose_kind(None);
        } else if self.tool != Tool::Select {
            self.set_tool(Tool::Select);
        } else {
            return false;
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests;
