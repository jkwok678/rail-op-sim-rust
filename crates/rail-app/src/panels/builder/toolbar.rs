//! The tools, undo and the overlays, in a bar that can be moved.

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Placement, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_editor::{
    Editor,
    tools::{Tool, direction::DirectionMode},
};
use rail_session::{documents::connection_problem, shortcuts::ShortcutId};

use crate::{commands::Command, map_view::MapView, shell::AppModel};

/// How much of the toolbar stays in sight however far it is dragged.
const VISIBLE_MARGIN: Pixels = px(40.);

/// Where the toolbar's top left corner is over the map, which the palette follows.
#[derive(Debug, Clone, Copy)]
pub(super) struct ToolbarPlace(pub Point<Pixels>);

impl Global for ToolbarPlace {}

impl ToolbarPlace {
    /// why: the window may have shrunk since the bar was put where it is.
    pub(super) fn shown(map: &Entity<MapView>, cx: &App) -> Point<Pixels> {
        let at = cx
            .try_global::<Self>()
            .map_or_else(Self::start, |place| place.0);
        within(at, map.read(cx).bounds().size)
    }

    /// why: under the button that opens a file, which has the corner.
    fn start() -> Point<Pixels> {
        point(px(16.), px(64.))
    }
}

fn within(at: Point<Pixels>, map: Size<Pixels>) -> Point<Pixels> {
    // why: the map has no size until it is first painted.
    if map.width <= px(0.) || map.height <= px(0.) {
        return at;
    }
    point(
        at.x.min(map.width - VISIBLE_MARGIN).max(px(0.)),
        at.y.min(map.height - VISIBLE_MARGIN).max(px(0.)),
    )
}

/// The drag of the bar by its handle.
#[derive(Clone)]
struct Carried;

pub struct Toolbar {
    editor: Entity<Editor>,
    map: Entity<MapView>,
    /// From the bar's corner to where its handle was taken.
    grip: Point<Pixels>,
    _observe: Subscription,
}

impl Toolbar {
    pub fn new(
        app: Entity<AppModel>,
        map: Entity<MapView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.set_global(ToolbarPlace(ToolbarPlace::start()));
        let editor = app.read(cx).editor().clone();
        let observe = cx.observe(&editor, |_, _, cx| cx.notify());
        Self {
            editor,
            map,
            grip: Point::default(),
            _observe: observe,
        }
    }

    fn edit(
        &self,
        edit: impl Fn(&mut Editor) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let editor = self.editor.clone();
        move |_, _, cx| {
            editor.update(cx, |editor, cx| {
                edit(editor);
                cx.notify();
            });
        }
    }
}

fn button(id: &'static str, icon: Lucide, name: impl Into<SharedString>) -> Button {
    Button::new(id)
        .ghost()
        .icon(icon)
        .accessibility_label(name)
        .tooltip_placement(Placement::Right)
}

/// A switch, which looks pressed while it is on.
fn switch(button: Button, on: bool) -> Button {
    let button = if on { button.secondary() } else { button };
    button.selected(on).toggled(on)
}

fn tool_button(tool: Tool) -> (&'static str, Lucide) {
    match tool {
        Tool::Select => ("tool-select", Lucide::MousePointer2),
        Tool::Add => ("tool-add", Lucide::Plus),
        Tool::Text => ("tool-text", Lucide::Type),
        Tool::Link => ("tool-link", Lucide::Link),
        Tool::Section => ("tool-section", Lucide::Ruler),
        Tool::Direction => ("tool-direction", Lucide::ArrowRight),
    }
}

/// The tooltip of undo or redo, which names the step it would take.
fn step_tip(verb: &'static str, step: Option<&str>, id: ShortcutId) -> String {
    let Some(step) = step else {
        return format!("Nothing to {}", verb.to_lowercase());
    };
    let mut letters = step.chars();
    let lowered: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_lowercase)
        .chain(letters)
        .collect();
    let keys = id.shortcut().display(crate::platform::IS_MAC);
    if lowered.is_empty() {
        format!("{verb} ({keys})")
    } else {
        format!("{verb} {lowered} ({keys})")
    }
}

impl Render for Toolbar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let at = ToolbarPlace::shown(&self.map, cx);
        let editor = self.editor.read(cx);
        let current = editor.tool();
        // why: the tooltip names the fault blocking the direction tool, not merely that one exists.
        let problem = connection_problem(editor.map(), editor.report());

        let tools = Tool::ALL.map(|tool| {
            let (id, icon) = tool_button(tool);
            let blocked = (tool == Tool::Direction)
                .then_some(problem.as_deref())
                .flatten();
            let tip = match blocked {
                Some(problem) => format!("{} \u{2014} {problem}", tool.label()),
                None => Command::Tool(tool).tooltip(),
            };
            switch(button(id, icon, tool.label()), current == tool)
                .tooltip(tip)
                .disabled(blocked.is_some())
                .on_click(self.edit(move |editor| editor.set_tool(tool)))
        });

        // why: erase belongs to the direction tool, so the same two clicks can clear the route they would have set.
        let erase = (current == Tool::Direction).then(|| {
            let erasing = editor.direction.mode == DirectionMode::Erase;
            let keys = ShortcutId::ToggleEraseMode
                .shortcut()
                .display(crate::platform::IS_MAC);
            let tip = if erasing {
                "Erasing directions \u{2014} click two tracks to clear the route between them"
            } else {
                "Erase directions \u{2014} retrace a route to remove it"
            };
            let next = if erasing {
                DirectionMode::Set
            } else {
                DirectionMode::Erase
            };
            let erase = button("erase-directions", Lucide::Eraser, "Erase directions");
            let erase = if erasing { erase.danger() } else { erase };
            erase
                .toggled(erasing)
                .tooltip(format!("{tip} ({keys})"))
                .on_click(self.edit(move |editor| editor.set_direction_mode(next)))
        });

        let history = editor.history();
        let undo = button("undo", Lucide::Undo2, "Undo")
            .tooltip(step_tip("Undo", history.undo_label(), ShortcutId::Undo))
            .disabled(history.undo_label().is_none())
            .on_click(self.edit(Editor::undo));
        let redo = button("redo", Lucide::Redo2, "Redo")
            .tooltip(step_tip("Redo", history.redo_label(), ShortcutId::Redo))
            .disabled(history.redo_label().is_none())
            .on_click(self.edit(Editor::redo));

        let links = editor.show_link_highlights;
        let link_name = if links {
            "Hide link highlights"
        } else {
            "Show link highlights"
        };
        let link_keys = ShortcutId::ToggleLinkHighlights
            .shortcut()
            .display(crate::platform::IS_MAC);
        let eye = if links { Lucide::Eye } else { Lucide::EyeOff };
        let link_switch = switch(button("link-highlights", eye, link_name), links)
            .tooltip(format!("{link_name} ({link_keys})"))
            .on_click(self.edit(|editor| {
                editor.show_link_highlights = !editor.show_link_highlights;
            }));

        let arrows = editor.show_directions;
        let arrow_name = if arrows {
            "Hide direction arrows"
        } else {
            "Show direction arrows"
        };
        let arrow_keys = ShortcutId::ToggleDirections
            .shortcut()
            .display(crate::platform::IS_MAC);
        // why: a different glyph from the link-highlight eye, so the two are distinct without the tooltip.
        let arrow_switch = switch(
            button("direction-arrows", Lucide::Route, arrow_name),
            arrows,
        )
        .tooltip(format!("{arrow_name} ({arrow_keys})"))
        .on_click(self.edit(|editor| editor.show_directions = !editor.show_directions));

        let theme = cx.theme();
        let rule = || div().mx_1().h(px(1.)).bg(theme.border);
        let handle = div()
            .id("toolbar-handle")
            .aria_label("Move toolbar")
            .flex()
            .justify_center()
            .py_0p5()
            .rounded_md()
            .cursor_grab()
            .text_color(theme.muted_foreground)
            .hover(|handle| handle.text_color(theme.foreground))
            .child(Icon::new(Lucide::GripVertical).small())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.grip = event.position - at;
                }),
            )
            // why: what follows the pointer is the bar itself, so the drag draws nothing.
            .on_drag(Carried, |_, _, _, cx| cx.new(|_| Empty))
            .test_support();

        div()
            .id("builder-toolbar")
            .aria_label("Tools")
            .absolute()
            .left(at.x)
            .top(at.y)
            .occlude()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background.opacity(0.95))
            .shadow_sm()
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Carried>, _, cx| {
                let map = this.map.read(cx).bounds().size;
                let at = within(event.event.position - this.grip, map);
                cx.set_global(ToolbarPlace(at));
                cx.notify();
            }))
            .child(handle)
            .children(tools)
            .children(erase)
            .child(rule())
            .child(undo)
            .child(redo)
            .child(rule())
            .child(link_switch)
            .child(arrow_switch)
            .test_support()
    }
}
