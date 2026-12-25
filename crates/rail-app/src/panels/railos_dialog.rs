//! The RailOS import dialog and import/export warnings banner.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::*,
    *,
};
use rail_session::documents::DocumentFileFormat;

use crate::railos_import::{ImportNotice, RailosImport, railos_download_names};

const TITLE: &str = "Import from RailOS";
const DESCRIPTION: &str = "Convert a RailOS railway (.rly), timetable (.ttb), or both. Select both files together to convert them as a pair, and with them any images the railway uses as pictures.";

pub type ClickCallback = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type FormatCallback = Box<dyn Fn(DocumentFileFormat, &mut Window, &mut App)>;
type SharedFormatCallback = Rc<dyn Fn(DocumentFileFormat, &mut Window, &mut App)>;

#[derive(Debug, Clone)]
pub enum RailosDialogState {
    Pick,
    Error(String),
    Converted {
        result: RailosImport,
        problem: Option<String>,
        warnings_open: bool,
    },
}

#[derive(Debug, Clone)]
pub struct RailosDialogModel {
    pub open: bool,
    pub state: RailosDialogState,
    pub format: DocumentFileFormat,
}

impl Default for RailosDialogModel {
    fn default() -> Self {
        Self {
            open: false,
            state: RailosDialogState::Pick,
            format: DocumentFileFormat::Json,
        }
    }
}

impl RailosDialogModel {
    pub fn open_with(&mut self, format: DocumentFileFormat) {
        self.format = format;
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.state = RailosDialogState::Pick;
    }

    pub fn set_format(&mut self, format: DocumentFileFormat) {
        self.format = format;
    }

    pub fn set_result(&mut self, result: RailosImport) {
        self.state = RailosDialogState::Converted {
            result,
            problem: None,
            warnings_open: false,
        };
    }

    pub fn set_error(&mut self, message: impl Into<String>) {
        self.state = RailosDialogState::Error(message.into());
    }

    pub fn set_save_problem(&mut self, problem: Option<String>) {
        if let RailosDialogState::Converted { problem: slot, .. } = &mut self.state {
            *slot = problem;
        }
    }

    pub fn toggle_warnings(&mut self) {
        if let RailosDialogState::Converted { warnings_open, .. } = &mut self.state {
            *warnings_open = !*warnings_open;
        }
    }
}

pub struct RailosDialogActions {
    pub on_close: ClickCallback,
    pub on_choose: ClickCallback,
    pub on_format_change: FormatCallback,
    pub on_toggle_warnings: ClickCallback,
    pub on_save: ClickCallback,
    pub on_open_in_editor: ClickCallback,
}

fn warning_count_label(count: usize) -> String {
    if count == 1 {
        "1 warning".to_owned()
    } else {
        format!("{count} warnings")
    }
}

fn warnings_list(
    toggle_id: &'static str,
    summary: String,
    warnings: &[String],
    expanded: bool,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let chevron = if expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    let warning_color = cx.theme().warning;
    let muted = cx.theme().muted_foreground;
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .id(toggle_id)
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1()
                .text_color(warning_color)
                .aria_label(summary.clone())
                .on_click(on_toggle)
                .child(Icon::new(chevron).size_3p5())
                .child(summary)
                .test_support(),
        )
        .when(expanded, |this| {
            this.child(
                div()
                    .id(SharedString::from(format!("{toggle_id}-list")))
                    .aria_label(warnings.join("\n"))
                    .child(
                        div()
                            .id(SharedString::from(format!("{toggle_id}-scroll")))
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .max_h(px(160.))
                            .pl_4()
                            .overflow_y_scrollbar()
                            .text_color(muted)
                            .children(warnings.iter().map(|warning| {
                                div()
                                    .flex()
                                    .items_start()
                                    .gap_1p5()
                                    .child(div().flex_none().child("\u{2022}"))
                                    .child(div().flex_1().min_w_0().child(warning.clone()))
                            })),
                    )
                    .test_support(),
            )
        })
}

fn format_button(
    id: &'static str,
    label: &'static str,
    option: DocumentFileFormat,
    selected: bool,
    on_change: SharedFormatCallback,
) -> Button {
    let button = Button::new(id)
        .xsmall()
        .label(label)
        .on_click(move |_, window, cx| on_change(option, window, cx));
    if selected {
        button.primary()
    } else {
        button.ghost()
    }
}

fn converted_summary(
    result: &RailosImport,
    format: DocumentFileFormat,
    warnings_open: bool,
    on_format_change: FormatCallback,
    on_toggle_warnings: ClickCallback,
    cx: &App,
) -> Div {
    let names = railos_download_names(result, format);
    let muted = cx.theme().muted_foreground;
    let on_format: SharedFormatCallback = Rc::from(on_format_change);
    let mut rows = Vec::new();
    if let (Some(railway), Some(download_name)) = (&result.railway, names.railway) {
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(railway.name.clone()),
                )
                .child(format!(
                    "\u{2192} {download_name} \u{2014} {}",
                    railway.summary
                )),
        );
    }
    if let (Some(timetable), Some(download_name)) = (&result.timetable, names.timetable) {
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(timetable.name.clone()),
                )
                .child(format!(
                    "\u{2192} {download_name} \u{2014} {}",
                    timetable.summary
                )),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(div().text_color(muted).child("Output format"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(format_button(
                            "railos-format-json",
                            "JSON",
                            DocumentFileFormat::Json,
                            format == DocumentFileFormat::Json,
                            Rc::clone(&on_format),
                        ))
                        .child(format_button(
                            "railos-format-yaml",
                            "YAML",
                            DocumentFileFormat::Yaml,
                            format == DocumentFileFormat::Yaml,
                            on_format,
                        )),
                ),
        )
        .child(div().flex().flex_col().gap_1().children(rows))
        .when(!result.warnings.is_empty(), |this| {
            this.child(warnings_list(
                "railos-warnings-toggle",
                warning_count_label(result.warnings.len()),
                &result.warnings,
                warnings_open,
                move |event, window, cx| on_toggle_warnings(event, window, cx),
                cx,
            ))
        })
}

/// Renders the RailOS import modal when `model.open` is true.
pub fn railos_dialog(
    model: &RailosDialogModel,
    actions: RailosDialogActions,
    cx: &App,
) -> AnyElement {
    if !model.open {
        return Empty.into_any_element();
    }
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    let RailosDialogActions {
        on_close,
        on_choose,
        on_format_change,
        on_toggle_warnings,
        on_save,
        on_open_in_editor,
    } = actions;

    let (summary, problem, is_converted) = match &model.state {
        RailosDialogState::Pick => (None, None, false),
        RailosDialogState::Error(message) => (None, Some(message.clone()), false),
        RailosDialogState::Converted {
            result,
            problem,
            warnings_open,
        } => (
            Some(converted_summary(
                result,
                model.format,
                *warnings_open,
                on_format_change,
                on_toggle_warnings,
                cx,
            )),
            problem.clone(),
            true,
        ),
    };

    let format_label = match model.format {
        DocumentFileFormat::Json => "JSON",
        DocumentFileFormat::Yaml => "YAML",
    };

    let header = div()
        .flex()
        .items_start()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .id("railos-dialog-title")
                        .aria_label(TITLE)
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .child(TITLE)
                        .test_support(),
                )
                .child(div().text_color(muted).child(DESCRIPTION)),
        )
        .child(
            Button::new("railos-close")
                .flex_none()
                .ghost()
                .xsmall()
                .icon(IconName::Close)
                .tooltip("Close")
                .on_click(move |event, window, cx| on_close(event, window, cx)),
        );

    let choose_label = if is_converted {
        "Choose other files\u{2026}"
    } else {
        "Choose files\u{2026}"
    };
    let footer = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_2()
        .child(
            Button::new("railos-choose")
                .outline()
                .small()
                .label(choose_label)
                .on_click(move |event, window, cx| on_choose(event, window, cx)),
        )
        .when(is_converted, |this| {
            this.child(
                Button::new("railos-save")
                    .outline()
                    .small()
                    .label(format!("Save {format_label}\u{2026}"))
                    .on_click(move |event, window, cx| on_save(event, window, cx)),
            )
            .child(
                Button::new("railos-open")
                    .primary()
                    .small()
                    .label("Open in editor")
                    .on_click(move |event, window, cx| on_open_in_editor(event, window, cx)),
            )
        });

    let dialog_card = div()
        .id("railos-dialog")
        .aria_label(TITLE)
        .occlude()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(512.))
        .max_w_full()
        .max_h_full()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .text_xs()
        .shadow_lg()
        .child(header)
        .children(summary)
        .children(problem.map(|message| {
            div()
                .id("railos-problem")
                .aria_label(message.clone())
                .text_color(danger)
                .child(message)
                .test_support()
        }))
        .child(footer)
        .test_support();

    div()
        .id("railos-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(black().opacity(0.4))
        .child(dialog_card)
        .into_any_element()
}

/// Renders the persistent import/export warnings banner when there are warnings to report.
pub fn import_warnings_notice(
    notice: &ImportNotice,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_dismiss: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    if notice.warnings.is_empty() {
        return Empty.into_any_element();
    }
    let (verb, outcome, show) = if notice.exported {
        (
            "exported",
            "parts a RailOS file cannot hold were changed or left out.",
            "Show what was changed or left out",
        )
    } else {
        (
            "imported",
            "parts RailOS could not hand over were left out.",
            "Show what was left out",
        )
    };
    let summary = format!(
        "{} {verb} with {}: {outcome}",
        notice.file_names.join(" and "),
        warning_count_label(notice.warnings.len()),
    );
    div()
        .id("import-notice")
        .aria_label(summary.clone())
        .occlude()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .max_w(px(448.))
        .px_3()
        .py_1p5()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .shadow_sm()
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().child(summary))
                .child(
                    Button::new("import-notice-dismiss")
                        .link()
                        .xsmall()
                        .label("Dismiss")
                        .on_click(on_dismiss),
                ),
        )
        .child(warnings_list(
            "import-notice-toggle",
            show.to_owned(),
            &notice.warnings,
            notice.expanded,
            on_toggle,
            cx,
        ))
        .test_support()
        .into_any_element()
}
