//! The timetable editor in the window: its panel and the cells picked for it.

use super::*;

impl Shell {
    /// Changes the timetable and tells whoever shows it.
    pub(super) fn edit_timetable(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut TimetableEditor, Option<&RailMap>),
    ) {
        let app = self.app.read(cx);
        let map = Arc::clone(app.editor().read(cx).map());
        app.timetable().clone().update(cx, |timetable, cx| {
            edit(timetable, Some(&map));
            cx.notify();
        });
    }

    pub(super) fn timetable_changed(&mut self, cx: &mut Context<Self>) {
        self.drop_answered_notice(cx);
        self.follow_pick(cx);
        cx.notify();
    }

    /// Whether the next click on the map fills a cell of the timetable.
    pub(super) fn picking(&self, cx: &App) -> bool {
        let app = self.app.read(cx);
        app.mode() == AppMode::Timetable && app.timetable().read(cx).pending_cell_pick().is_some()
    }

    pub(super) fn follow_pick(&mut self, cx: &mut Context<Self>) {
        let picking = self.picking(cx);
        self.map.update(cx, |map, cx| map.set_picking(picking, cx));
    }

    /// Makes the timetable editor's panel on the way into its mode, and drops it on the way out.
    pub(super) fn timetable_panel_for(
        &mut self,
        mode: AppMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mode != AppMode::Timetable {
            self.timetable_panel = None;
        } else if self.timetable_panel.is_none() {
            let app = self.app.read(cx);
            let (timetable, railway) = (app.timetable().clone(), app.editor().clone());
            let panel = cx.new(|cx| TimetablePanel::new(timetable, railway, window, cx));
            let saves = cx.subscribe_in(
                &panel,
                window,
                |this, _, file: &SaveAnalysis, window, cx| {
                    this.save_text(file.file_name.clone(), file.text.clone(), window, cx);
                },
            );
            self.timetable_panel = Some((panel, saves));
        }
    }
}
