//! The pieces the add tool places.

use gpui_kit::{component::ActiveTheme as _, prelude::*, *};
use rail_editor::{Editor, tools::Tool};

use super::{
    piece_list::{PieceAction, PieceList},
    toolbar::ToolbarPlace,
};
use crate::{map_view::MapView, shell::AppModel};

/// How far right of the toolbar the palette starts.
const OFFSET_FROM_TOOLBAR: Pixels = px(56.);
const WIDTH: Pixels = px(264.);
/// The palette is never so short that nothing can be picked from it.
const MIN_HEIGHT: Pixels = px(160.);

pub struct Palette {
    app: Entity<AppModel>,
    editor: Entity<Editor>,
    map: Entity<MapView>,
    scroll: ScrollHandle,
    _observe: [Subscription; 3],
}

impl Palette {
    pub fn new(
        app: Entity<AppModel>,
        map: Entity<MapView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = app.read(cx).editor().clone();
        let observe = [
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.observe(&app, |_, _, cx| cx.notify()),
            cx.observe_global::<ToolbarPlace>(|_, cx| cx.notify()),
        ];
        Self {
            app,
            editor,
            map,
            scroll: ScrollHandle::new(),
            _observe: observe,
        }
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.read(cx);
        if editor.tool() != Tool::Add {
            return Empty.into_any_element();
        }
        let toolbar = ToolbarPlace::shown(&self.map, cx);
        let shared = self.editor.clone();
        let list = PieceList::new(
            "Add",
            editor.palette,
            editor.aspect,
            self.app.read(cx).settings().signals_on_right,
            move |action, _, cx| {
                shared.update(cx, |editor, cx| {
                    match action {
                        PieceAction::Kind(kind) => editor.choose_kind(kind),
                        PieceAction::Piece(piece) => editor.choose_piece(piece),
                        PieceAction::Aspect(aspect) => editor.choose_aspect(aspect),
                        PieceAction::Close => editor.set_tool(Tool::Select),
                    }
                    cx.notify();
                });
            },
        )
        .selected(editor.piece);

        let map = self.map.read(cx).bounds().size.height;
        let mut height = window.viewport_size().height * 0.75;
        if map > px(0.) {
            height = height.min(map - toolbar.y - px(8.)).max(MIN_HEIGHT);
        }
        let theme = cx.theme();
        div()
            .id("palette")
            .aria_label("Add palette")
            .absolute()
            .left(toolbar.x + OFFSET_FROM_TOOLBAR)
            .top(toolbar.y)
            .occlude()
            .w(WIDTH)
            .max_h(height)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p_3()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background.opacity(0.95))
            .shadow_sm()
            .child(list)
            .test_support()
            .into_any_element()
    }
}
