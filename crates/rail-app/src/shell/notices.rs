//! What the window says over the map: problems, refusals and a pick under way.

use super::*;

impl Shell {
    pub(super) fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async { updates::check_for_updates() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.update_notice = Some(result);
                cx.notify();
            });
        });
    }

    pub(super) fn drop_answered_notice(&mut self, cx: &App) {
        if let Some(mode) = self.blocked_notice
            && self.refusal(mode, cx).is_none()
        {
            self.blocked_notice = None;
        }
    }

    /// What is wrong or missing, one card to each.
    pub(super) fn notices(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let refused = self
            .blocked_notice
            .and_then(|mode| Some((mode, self.refusal(mode, cx)?)));
        let pick_notice = side_panel::is_narrow(window) && self.picking(cx);
        let app = self.app.read(cx);
        let problem = app.problem().cloned();
        // why: the timetable editor's panel says this itself, and a session has no use for it.
        let timetable_problem = (app.mode() == AppMode::Railway)
            .then(|| app.timetable().read(cx).load_error())
            .flatten()
            .map(|message| SharedString::from(message.to_owned()));
        let failure = app.session().and_then(|session| {
            let session = session.read(cx);
            (session.status == SessionStatus::Error).then(|| session.error.clone())
        });

        let mut notices = Vec::new();
        if let Some(import_notice) = &self.import_notice {
            notices.push(panels::railos_dialog::import_warnings_notice(
                import_notice,
                cx.listener(|this, _, _, cx| {
                    if let Some(notice) = &mut this.import_notice {
                        notice.expanded = !notice.expanded;
                        cx.notify();
                    }
                }),
                cx.listener(|this, _, window, cx| {
                    this.import_notice = None;
                    this.focus.focus(window, cx);
                    cx.notify();
                }),
                cx,
            ));
        }
        if let Some(update) = self.update_notice.clone() {
            let (id, text, is_error, download_url) = match update {
                UpdateCheck::UpToDate { current } => (
                    "update-notice-ok",
                    format!("Rail Ops Sim {current} is up to date."),
                    false,
                    None,
                ),
                UpdateCheck::Available {
                    latest,
                    download_url,
                    ..
                } => (
                    "update-notice-available",
                    format!("Rail Ops Sim {latest} is available."),
                    false,
                    Some(download_url),
                ),
                UpdateCheck::Failed(message) => (
                    "update-notice-failed",
                    format!("Could not check for updates: {message}"),
                    true,
                    None,
                ),
            };
            let card = div()
                .id(id)
                .aria_label(text.clone())
                .occlude()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .px_3()
                .py_1p5()
                .rounded_lg()
                .border_1()
                .border_color(if is_error {
                    cx.theme().warning
                } else {
                    cx.theme().border
                })
                .bg(cx.theme().background)
                .shadow_sm()
                .text_xs()
                .child(div().flex_1().min_w_0().child(text))
                .children(download_url.map(|url| {
                    Button::new("update-download")
                        .outline()
                        .xsmall()
                        .label("Download\u{2026}")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let url = url.clone();
                            this.update_task = cx.spawn_in(window, async move |this, cx| {
                                let opened = cx
                                    .background_spawn(async move { updates::open_download(&url) })
                                    .await;
                                if let Err(error) = opened {
                                    let _ = this.update(cx, |this, cx| {
                                        this.set_problem(Some(error.into()), cx);
                                    });
                                }
                            });
                        }))
                }))
                .child(
                    Button::new("update-dismiss")
                        .link()
                        .xsmall()
                        .label("Dismiss")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.update_notice = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                )
                .test_support()
                .into_any_element();
            notices.push(card);
        }
        if let Some(problem) = problem {
            notices.push(
                div()
                    .id("load-problem-text")
                    .aria_label(problem.clone())
                    .occlude()
                    .w_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .child(
                        Alert::error("load-problem", problem.to_string()).on_close(cx.listener(
                            |this, _, window, cx| {
                                this.set_problem(None, cx);
                                this.focus.focus(window, cx);
                            },
                        )),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        if let Some(problem) = timetable_problem {
            notices.push(
                div()
                    .id("timetable-problem-text")
                    .aria_label(problem.clone())
                    .occlude()
                    .w_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .child(
                        Alert::error("timetable-problem", problem.to_string()).on_close(
                            cx.listener(|this, _, window, cx| {
                                this.edit_timetable(cx, |timetable, _| {
                                    timetable.set_load_error(None);
                                });
                                this.focus.focus(window, cx);
                            }),
                        ),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        if let Some(failure) = failure {
            let message = failure.unwrap_or_default();
            notices.push(
                div()
                    .id("session-error")
                    .aria_label(message.clone())
                    .occlude()
                    .w_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .child(
                        Alert::error("session-error-alert", message)
                            .title("The simulation stopped"),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        if let Some((mode, blocked)) = refused {
            let text = blocked.notice(mode);
            let open = match blocked {
                OperateBlocked::NoRailway => Some(("Open railway\u{2026}", None::<AppMode>)),
                // why: it is the railway that needs work, which is on the screen.
                OperateBlocked::Unfinished => None,
                OperateBlocked::NoTimetable
                | OperateBlocked::TooManyRuns(_)
                | OperateBlocked::TimetableErrors => {
                    Some(("Open timetable", Some(AppMode::Timetable)))
                }
            };
            notices.push(
                div()
                    .id("needed")
                    .aria_label(text.clone())
                    .occlude()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .shadow_sm()
                    .text_xs()
                    .child(div().flex_1().child(text))
                    .children(open.map(|(label, to)| {
                        Button::new("open-needed")
                            .outline()
                            .xsmall()
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| match to {
                                Some(mode) => this.request_mode(mode, window, cx),
                                None => this.choose_files(cx),
                            }))
                    }))
                    .child(
                        Button::new("dismiss-needed")
                            .link()
                            .xsmall()
                            .label("Dismiss")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.blocked_notice = None;
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        if pick_notice {
            notices.push(side_panel::cell_pick_notice(
                cx.listener(|this, _, window, cx| {
                    this.edit_timetable(cx, |timetable, _| timetable.cancel_cell_pick());
                    this.focus.focus(window, cx);
                }),
                cx,
            ));
        }
        notices
    }
}
