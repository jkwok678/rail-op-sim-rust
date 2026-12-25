//! What keys, menus and buttons ask for, and when each is to be had.

use super::*;

impl Shell {
    pub(super) fn shortcut_state(&self, cx: &App) -> ShortcutState {
        let app = self.app.read(cx);
        let session = app.session().map(|session| session.read(cx));
        let editor = app.editor().read(cx);
        let timetable = app.timetable().read(cx);
        let writing = app.mode() == AppMode::Timetable;
        let keys = if writing {
            let toolbar = timetable.service_toolbar();
            TimetableKeys {
                can_step: timetable.can_step(),
                can_move_action_up: timetable.can_move_action_up(),
                can_move_action_down: timetable.can_move_action_down(),
                can_next_issue: timetable.can_next_issue(),
                can_copy: toolbar.can_copy,
                can_paste: toolbar.can_paste,
                can_move_service_up: toolbar.can_move_up,
                can_move_service_down: toolbar.can_move_down,
                picking: timetable.pending_cell_pick().is_some(),
            }
        } else {
            TimetableKeys::default()
        };
        ShortcutState {
            timetable: keys,
            mode: app.mode(),
            session_open: session.is_some(),
            can_call_on: session
                .and_then(|session| session.view.as_ref())
                .is_some_and(|view| view.trains.iter().any(|train| train.calling_on_allowed)),
            operate_dialog_open: session.is_some_and(|session| session.operate_dialog_open()),
            documents_locked: app.home_open()
                || app.saves_open()
                || app.asking()
                || self.railos.open,
            shortcuts_open: app.shortcuts_open(),
            direction_tool: editor.tool() == Tool::Direction,
            element_selected: editor.selected_element.is_some(),
            area_selected: editor.selected_area.is_some(),
            piece_held: editor.held.is_some(),
            can_undo: if writing {
                timetable.can_undo()
            } else {
                editor.history().undo_label().is_some()
            },
            can_redo: if writing {
                timetable.can_redo()
            } else {
                editor.history().redo_label().is_some()
            },
            railway_connected: editor.report().connected,
            edit_dialog_open: editor.label.pending.is_some() || editor.label.pending_name.is_some(),
        }
    }

    /// why: a menu can be clicked while a field has the focus, which then keeps its own editing.
    pub(super) fn leave_to_field(
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let action: Box<dyn Action> = match command {
            Command::Key(ShortcutId::Undo) => Box::new(input::Undo),
            Command::Key(ShortcutId::Redo) => Box::new(input::Redo),
            Command::Key(ShortcutId::Cut) => Box::new(input::Cut),
            Command::Key(ShortcutId::Copy) => Box::new(input::Copy),
            Command::Key(ShortcutId::Paste) => Box::new(input::Paste),
            Command::Key(ShortcutId::DeleteElement) => Box::new(input::Delete),
            _ => return false,
        };
        if window.focused_input(cx).is_none() {
            return false;
        }
        window.dispatch_action(action, cx);
        true
    }

    /// Does what a key, a menu item or a button asked, unless it is not to be had just now.
    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        // why: a question about losing work waits for its answer, and nothing may open behind it.
        let answers = matches!(
            command,
            Command::Key(ShortcutId::Escape)
                | Command::CloseWindow
                | Command::Minimize
                | Command::ZoomWindow
        );
        if Self::leave_to_field(command, window, cx)
            || (self.question.is_some() && !answers)
            || !command.is_live(&self.shortcut_state(cx))
        {
            return;
        }
        match command {
            Command::Key(id) => self.run_key(id, window, cx),
            Command::Tool(tool) => self.edit(cx, |editor| editor.set_tool(tool)),
            Command::Toggle(toggle) => self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.flip(toggle), cx);
            }),
            Command::Theme(choice) => self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.theme = choice, cx);
            }),
            Command::NewRailway => self.new_railway(window, cx),
            Command::SaveRailwayAs => self.save_railway(true, window, cx),
            Command::SaveTimetableAs => self.save_timetable(true, window, cx),
            Command::ClearTimetable => self.clear_timetable(window, cx),
            Command::Export(export) => self.export_timetable(export, window, cx),
            Command::SaveImage(kind) => self.save_image(kind, window, cx),
            Command::ImportRailos => self.open_railos_dialog(cx),
            Command::ExportRailos => self.export_railos_timetable(window, cx),
            Command::SaveFormat(format) => self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.save_format = format, cx);
            }),
            Command::Tutorial(lesson) => self.start_tutorial(lesson, window, cx),
            Command::CheckUpdates => self.check_for_updates(window, cx),
            Command::Saves => self.app.update(cx, |app, cx| app.set_saves_open(true, cx)),
            Command::Scenario(at) => {
                if let Some(scenario) = SCENARIOS.get(at) {
                    let source = Source::Scenario {
                        scenario,
                        timetable: scenario.default_timetable,
                    };
                    self.open(source, window, cx);
                }
            }
            Command::Home => self.app.update(cx, |app, cx| app.show_home(cx)),
            Command::SaveLog => self.act(cx, |session| {
                session.save_performance_log(FileTime::now());
            }),
            Command::Summary => self.act(cx, |session| session.toggle_summary()),
            Command::Pan(pan) => self.pan(pan, PAN_KEY_STEP, cx),
            Command::CloseWindow => window.remove_window(),
            Command::Minimize => window.minimize_window(),
            Command::ZoomWindow => window.zoom_window(),
        }
    }

    pub(super) fn run_key(&mut self, id: ShortcutId, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            ShortcutId::ToggleTrackInfo
            | ShortcutId::ToggleTrainInfo
            | ShortcutId::ToggleTrainTimetable
            | ShortcutId::ToggleGrid
            | ShortcutId::ToggleDirections => {
                // why: bound as the switches, which is how they come here.
                if let Some(toggle) = crate::settings::Toggle::ALL
                    .into_iter()
                    .find(|&toggle| Command::Toggle(toggle).shortcut() == Some(id))
                {
                    self.run(Command::Toggle(toggle), window, cx);
                }
            }
            ShortcutId::OperateRunPause => self.act(cx, |session| session.run_or_pause()),
            ShortcutId::OperateSlower => {
                self.act(cx, |session| session.change_speed(SpeedStep::Slower));
            }
            ShortcutId::OperateFaster => {
                self.act(cx, |session| session.change_speed(SpeedStep::Faster));
            }
            ShortcutId::RouteAuto => {
                self.act(cx, |session| session.choose_route_kind(RouteKind::Auto));
            }
            ShortcutId::RouteAutoAll => self.act(cx, |session| session.set_all_auto_routes()),
            ShortcutId::RoutePreferred => {
                self.act(cx, |session| {
                    session.choose_route_kind(RouteKind::Preferred)
                });
            }
            ShortcutId::RouteUnrestricted => {
                self.act(cx, |session| {
                    session.choose_route_kind(RouteKind::Unrestricted);
                });
            }
            ShortcutId::RouteCallOn => self.act(cx, |session| session.toggle_call_on()),
            ShortcutId::RouteCancel => self.act(cx, |session| session.toggle_route_cancel()),
            ShortcutId::OperateLog => self.act(cx, |session| session.toggle_log()),
            ShortcutId::OperateActionsDue => {
                self.act(cx, |session| session.toggle_actions_due());
            }
            ShortcutId::ZoomIn => self.map.update(cx, MapView::zoom_in),
            ShortcutId::ZoomOut => self.map.update(cx, MapView::zoom_out),
            ShortcutId::FitToView => self.map.update(cx, MapView::fit_to_view),
            ShortcutId::GoHome => self.map.update(cx, MapView::go_home),
            ShortcutId::ToolSelect => self.edit(cx, |editor| editor.set_tool(Tool::Select)),
            ShortcutId::ToolAdd => self.edit(cx, |editor| editor.set_tool(Tool::Add)),
            ShortcutId::ToolText => self.edit(cx, |editor| editor.set_tool(Tool::Text)),
            ShortcutId::ToolLink => self.edit(cx, |editor| editor.set_tool(Tool::Link)),
            ShortcutId::ToolSection => self.edit(cx, |editor| editor.set_tool(Tool::Section)),
            ShortcutId::ToolDirection => self.edit(cx, |editor| editor.set_tool(Tool::Direction)),
            ShortcutId::ToggleEraseMode => self.edit(cx, |editor| {
                editor.direction.mode = match editor.direction.mode {
                    DirectionMode::Set => DirectionMode::Erase,
                    DirectionMode::Erase => DirectionMode::Set,
                };
            }),
            ShortcutId::ToggleLinkHighlights => self.edit(cx, |editor| {
                editor.show_link_highlights = !editor.show_link_highlights;
            }),
            ShortcutId::ModeRailway => self.request_mode(AppMode::Railway, window, cx),
            ShortcutId::ModeTimetable => self.request_mode(AppMode::Timetable, window, cx),
            ShortcutId::PrevService => self.edit_timetable(cx, |timetable, _| {
                timetable.step_selected_service(MoveDirection::Up);
            }),
            ShortcutId::NextService => self.edit_timetable(cx, |timetable, _| {
                timetable.step_selected_service(MoveDirection::Down);
            }),
            ShortcutId::NextIssue => self.edit_timetable(cx, |timetable, _| {
                timetable.jump_to_next_issue();
            }),
            ShortcutId::MoveActionUp => self.edit_timetable(cx, |timetable, map| {
                timetable.move_selected_action(MoveDirection::Up, map);
            }),
            ShortcutId::MoveActionDown => self.edit_timetable(cx, |timetable, map| {
                timetable.move_selected_action(MoveDirection::Down, map);
            }),
            ShortcutId::MoveServiceUp => self.edit_timetable(cx, |timetable, map| {
                timetable.move_entry(MoveDirection::Up, map);
            }),
            ShortcutId::MoveServiceDown => self.edit_timetable(cx, |timetable, map| {
                timetable.move_entry(MoveDirection::Down, map);
            }),
            ShortcutId::ModeOperate => self.request_mode(AppMode::Operate, window, cx),
            ShortcutId::SetHome => {
                if let Some(home) = self.map.read(cx).visible_home() {
                    self.edit(cx, |editor| editor.set_home(home));
                }
            }
            ShortcutId::Undo
            | ShortcutId::Redo
            | ShortcutId::Cut
            | ShortcutId::Copy
            | ShortcutId::Paste
                if self.app.read(cx).mode() == AppMode::Timetable =>
            {
                self.edit_timetable(cx, |timetable, map| match id {
                    ShortcutId::Undo => timetable.undo(map),
                    ShortcutId::Redo => timetable.redo(map),
                    ShortcutId::Cut => timetable.cut_entry(map),
                    ShortcutId::Copy => timetable.copy_entry(),
                    _ => timetable.paste_entry(map),
                });
            }
            ShortcutId::Undo => self.edit(cx, Editor::undo),
            ShortcutId::Redo => self.edit(cx, Editor::redo),
            ShortcutId::Cut => self.app.update(cx, AppModel::cut),
            ShortcutId::Copy => self.app.update(cx, AppModel::copy),
            ShortcutId::Paste => self.app.update(cx, AppModel::paste),
            ShortcutId::DeleteElement | ShortcutId::DeleteElementBackspace => {
                self.edit(cx, Editor::delete_selection);
            }
            ShortcutId::Save if self.app.read(cx).mode() == AppMode::Operate => {
                self.app.update(cx, |app, cx| app.set_saves_open(true, cx));
            }
            ShortcutId::Save if self.app.read(cx).mode() == AppMode::Timetable => {
                self.save_timetable(false, window, cx);
            }
            ShortcutId::Save => self.save_railway(false, window, cx),
            ShortcutId::Load => self.choose_files(cx),
            ShortcutId::Help => self.app.update(cx, |app, cx| {
                app.set_shortcuts_open(!app.shortcuts_open(), cx);
            }),
            ShortcutId::Escape => self.escape(window, cx),
        }
    }

    pub(super) fn act(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut rail_session::session::Session),
    ) {
        if let Some(operating) = &self.operating {
            operating.operation.session.update(cx, |session, cx| {
                act(session);
                cx.notify();
            });
        }
    }

    pub(super) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.question.is_some() {
            self.keep_work(window, cx);
            return;
        }
        if self.railos.open {
            self.close_railos_dialog(window, cx);
            return;
        }
        let app = self.app.read(cx);
        if app.shortcuts_open() {
            self.close_shortcuts(cx);
            return;
        }
        if app.saves_open() || app.home_open() {
            self.welcome
                .update(cx, |welcome, cx| welcome.escape(window, cx));
            return;
        }
        if app.mode() == AppMode::Railway {
            self.edit(cx, |editor| {
                editor.escape();
            });
            return;
        }
        if app.mode() == AppMode::Timetable {
            // why: the map is read-only here, so a pick is all there is to back out of.
            if self.picking(cx) {
                self.edit_timetable(cx, |timetable, _| timetable.cancel_cell_pick());
            }
            return;
        }
        let Some(session) = app.session().map(|session| session.read(cx)) else {
            return;
        };
        let action = resolve_escape(&EscapeContext {
            shortcuts_open: false,
            operate_dialog_open: session.operate_dialog_open(),
            train_menu_open: session.train_menu.is_some(),
            route_start: session.route_start.is_some(),
            cancel_armed: session.cancel_armed,
        });
        match action {
            EscapeAction::None => {}
            EscapeAction::CloseTrainMenu => self.act(cx, |session| session.close_train_menu()),
            EscapeAction::AbandonRoute => self.act(cx, |session| session.abandon_route()),
            EscapeAction::DisarmRouteCancel => {
                self.act(cx, |session| session.disarm_route_cancel());
            }
        }
    }

    pub(super) fn close_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.app
            .update(cx, |app, cx| app.set_shortcuts_open(false, cx));
    }

    /// Moves the map so that more of what lies that way comes into view.
    pub(super) fn pan(&mut self, pan: Pan, step: f64, cx: &mut Context<Self>) {
        let delta = match pan {
            Pan::Up => vec2(0.0, step),
            Pan::Down => vec2(0.0, -step),
            Pan::Left => vec2(step, 0.0),
            Pan::Right => vec2(-step, 0.0),
        };
        self.map.update(cx, |map, cx| {
            let mut camera = map.camera();
            camera.pan_by(delta);
            map.set_camera(camera, cx);
        });
    }

    pub(super) fn zoom_to(&mut self, zoom: f64, cx: &mut Context<Self>) {
        self.map.update(cx, |map, cx| {
            let bounds = map.bounds();
            let centre = vec2(
                f64::from(f32::from(bounds.size.width)) / 2.0,
                f64::from(f32::from(bounds.size.height)) / 2.0,
            );
            let mut camera = map.camera();
            camera.zoom_to(zoom, centre);
            map.set_camera(camera, cx);
        });
        self.zoom_shown = self.map.read(cx).camera().zoom();
        cx.notify();
    }

    pub(super) fn show_zoom(&mut self, zoom: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_shown = zoom;
        self.slider
            .update(cx, |slider, cx| slider.set_value(zoom as f32, window, cx));
        cx.notify();
    }
}
