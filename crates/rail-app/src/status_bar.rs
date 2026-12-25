//! The bar along the bottom: the state of the track, the clock, and what is always to hand.

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::DropdownMenu as _,
        tooltip::Tooltip,
    },
    prelude::*,
    *,
};
use rail_core::timetable::{Cell, format_sim_time};
use rail_editor::{timetable::unusable_timetable_reason, tools::Tool};
use rail_session::{
    documents::{ConnectivityTone, DocumentFileFormat, describe_connectivity, problem_cells},
    operate_text::{run_label, speed_label},
    saves::AppMode,
    shortcuts::ShortcutId,
};

use crate::{
    commands::{Command, Run},
    map_image::{self, ImageKind},
    platform,
    settings::{ThemeChoice, Toggle},
    shell::{Shell, TimetableExport},
};

/// `shown` is the problem last gone to.
pub fn status_bar(
    shell: &Shell,
    shown: Option<Cell>,
    focus: FocusHandle,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let app = shell.app().read(cx);
    let settings = *app.settings();
    let pill = {
        let (map, report) = shell.track_state(cx);
        let pill = describe_connectivity(map, report, shown);
        let cells = if report.complete {
            Vec::new()
        } else {
            problem_cells(map, report)
        };
        let at = shown.and_then(|shown| cells.iter().position(|&cell| cell == shown));
        let next = cells
            .get(at.map_or(0, |at| (at + 1) % cells.len().max(1)))
            .copied();
        (pill, next)
    };
    let mode = app.mode();
    let editor = app.editor().read(cx);
    let hint = (mode == AppMode::Railway && editor.tool() == Tool::Direction)
        .then_some(editor.direction.hint)
        .flatten();
    let writing = mode == AppMode::Timetable;
    let format = if writing {
        app.timetable_document().format
    } else {
        app.document().format
    };
    let format = match format {
        DocumentFileFormat::Json => "JSON",
        DocumentFileFormat::Yaml => "YAML",
    };
    let timetable = app.timetable().read(cx);
    let unusable = writing
        .then(|| unusable_timetable_reason(timetable.timetable(), timetable.issues()))
        .flatten();
    let clock = app
        .session()
        .and_then(|session| session.read(cx).view.clone())
        .map(|view| {
            format!(
                "\u{b7} {} {} \u{2014} {}",
                format_sim_time(view.time, true),
                speed_label(view.speed),
                run_label(Some(view.run))
            )
        });
    let theme = cx.theme();
    let pill = {
        let (pill, next) = pill;
        let colour = match pill.tone {
            ConnectivityTone::Muted => theme.muted_foreground,
            ConnectivityTone::Complete => theme.green,
            ConnectivityTone::Warning => theme.warning,
        };
        div()
            .id("track-state")
            .aria_label(pill.label.clone())
            .flex()
            .items_center()
            .gap_1p5()
            .child(div().size_1p5().rounded_full().bg(colour))
            .child(pill.label)
            .when_some(next, |this, next| {
                this.cursor_pointer()
                    .tooltip(|window, cx| {
                        Tooltip::new("Show the next problem on the map").build(window, cx)
                    })
                    .on_click(cx.listener(move |shell, _, _, cx| shell.show_problem(next, cx)))
            })
            .test_support()
    };
    let hint = hint.map(|hint| {
        let text = format!("\u{b7} {hint}");
        div()
            .id("direction-hint")
            .aria_label(text.clone())
            .text_color(theme.warning)
            .child(text)
            .test_support()
    });

    let small = |id: &'static str| Button::new(id).ghost().xsmall();
    let run = |id: &'static str, command: Command, cx: &mut Context<Shell>| {
        Button::new(id)
            .ghost()
            .xsmall()
            .tooltip(command.tooltip())
            .on_click(cx.listener(move |shell, _, window, cx| shell.run(command, window, cx)))
    };
    let home = small("home")
        .label("Home")
        .on_click(cx.listener(|shell, _, _, cx| {
            shell
                .app()
                .update(cx, |app, cx| app.set_home_open(true, cx));
        }));
    // why: saves are worth opening before there is a session, which the key for saving needs.
    let saves = small("saves")
        .label("Saves")
        .on_click(cx.listener(|shell, _, _, cx| {
            shell
                .app()
                .update(cx, |app, cx| app.set_saves_open(true, cx));
        }));
    let keys = run("shortcuts", Command::Key(ShortcutId::Help), cx).label("Shortcuts");
    let operating = mode == AppMode::Operate;
    let new_document = (!operating).then(|| {
        let (id, command, label) = if writing {
            (
                "clear-timetable",
                Command::ClearTimetable,
                "Clear timetable",
            )
        } else {
            ("new-railway", Command::NewRailway, "New railway")
        };
        small(id)
            .icon(Lucide::FilePlus)
            .tooltip(label)
            .accessibility_label(label)
            .on_click(cx.listener(move |shell, _, window, cx| {
                shell.run(command, window, cx);
            }))
    });
    let save = run("save-file", Command::Key(ShortcutId::Save), cx)
        .icon(Lucide::Save)
        .tooltip(if operating {
            "Save \u{2014} leave operate mode to save the railway or timetable".to_owned()
        } else {
            let document = if writing { "timetable" } else { "map" };
            format!(
                "Save {document} as {format} ({})",
                ShortcutId::Save.shortcut().display(platform::IS_MAC)
            )
        })
        .disabled(operating);
    let save_as = (!operating).then(|| {
        let command = if writing {
            Command::SaveTimetableAs
        } else {
            Command::SaveRailwayAs
        };
        run("save-as", command, cx)
            .icon(Lucide::SaveAll)
            .accessibility_label(command.label())
    });
    let import_railos = (!operating).then(|| {
        run("import-railos", Command::ImportRailos, cx)
            .icon(Lucide::FileInput)
            .tooltip("Import from RailOS (.rly / .ttb)")
            .accessibility_label("Import from RailOS (.rly / .ttb)")
    });
    let export_railos = writing.then(|| {
        run("export-railos", Command::ExportRailos, cx)
            .icon(Lucide::FileOutput)
            .tooltip("Export for RailOS (.ttb). Track positions only match the original RailOS railway (.rly).")
            .accessibility_label("Export for RailOS (.ttb)")
    });
    let exports: Vec<_> = [
        (
            "export-text-list",
            TimetableExport::TextList,
            Lucide::List,
            "in time order",
        ),
        (
            "export-spreadsheet",
            TimetableExport::Spreadsheet,
            Lucide::Table,
            "with a column for each train",
        ),
    ]
    .into_iter()
    .filter(|_| writing)
    .map(|(id, export, icon, detail)| {
        let command = Command::Export(export);
        let label = command.label();
        run(id, command, cx)
            .icon(icon)
            .accessibility_label(label)
            // why: a disabled button says nothing, and this one has to give its reason.
            .tooltip(match unusable {
                Some(reason) => format!("{label}. {reason}."),
                None => format!("{label}, {detail}."),
            })
            .when(unusable.is_some(), |button| button.opacity(0.5))
    })
    .collect();
    let imaging = shell.is_imaging();
    let image_focus = focus.clone();
    let save_image = small("save-image")
        .icon(Lucide::Image)
        .loading(imaging)
        .tooltip(map_image::LABEL)
        .accessibility_label(map_image::LABEL)
        .disabled(imaging)
        .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
            let mut menu = menu.action_context(image_focus.clone());
            for kind in ImageKind::ALL
                .into_iter()
                .filter(|&kind| operating || kind != ImageKind::Operating)
            {
                menu = menu.menu(kind.label(), Box::new(Run(Command::SaveImage(kind))));
            }
            menu
        });
    let menu = small("settings")
        .icon(IconName::Settings)
        .tooltip("Settings")
        .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
            let mut menu = menu.action_context(focus.clone());
            // why: the flashing and the arrows are switched by their own buttons.
            for toggle in Toggle::ALL
                .into_iter()
                .filter(|&toggle| !matches!(toggle, Toggle::FlashWarnings | Toggle::Directions))
            {
                menu = menu.menu_with_check(
                    toggle.label(),
                    settings.is_on(toggle),
                    Box::new(Run(Command::Toggle(toggle))),
                );
            }
            menu = menu.separator();
            for choice in ThemeChoice::ALL {
                menu = menu.menu_with_check(
                    choice.label(),
                    settings.theme == choice,
                    Box::new(Run(Command::Theme(choice))),
                );
            }
            menu = menu.separator();
            for format in [DocumentFileFormat::Json, DocumentFileFormat::Yaml] {
                let command = Command::SaveFormat(format);
                menu = menu.menu_with_check(
                    command.label(),
                    settings.save_format == format,
                    Box::new(Run(command)),
                );
            }
            menu
        });
    let dark = cx.theme().is_dark();
    let other = if dark {
        ThemeChoice::Light
    } else {
        ThemeChoice::Dark
    };
    let switch = run("theme", Command::Theme(other), cx)
        .icon(if dark { IconName::Sun } else { IconName::Moon })
        .tooltip(if dark {
            "Switch to light mode"
        } else {
            "Switch to dark mode"
        });

    let theme = cx.theme();
    div()
        .id("status-bar")
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_3()
        .h_7()
        .px_3()
        .border_t_1()
        .border_color(theme.status_bar_border)
        .bg(theme.status_bar)
        .text_size(px(11.))
        .text_color(theme.muted_foreground)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(pill)
                .children(hint)
                .children(clock.map(|clock| {
                    div()
                        .id("clock")
                        .aria_label(clock.clone())
                        .child(clock)
                        .test_support()
                })),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .child(home)
                .child(saves)
                .child(keys)
                .children(new_document)
                .child(save)
                .children(save_as)
                .children(import_railos)
                .children(export_railos)
                .child(save_image)
                .children(exports)
                .child(menu)
                .child(switch),
        )
}
