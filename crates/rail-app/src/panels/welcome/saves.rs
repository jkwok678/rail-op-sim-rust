//! The saves dialog: save under a name, open, rename and delete.

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::Input,
        spinner::Spinner,
    },
    prelude::*,
    *,
};
use rail_session::{
    messages::RequestId,
    saves::{
        AUTOSAVE_ID, AppMode, DamagedSave, SaveContents, SaveError, SaveRecord, SaveStore,
        checked_name, new_save_id, saved_at, session_lost_message,
    },
};

use super::{Welcome, backdrop, card, line};

const DESCRIPTION: &str = "Saves are copies kept on this computer. Opening one does not change it.";
const NO_STORE: &str = "Your saves could not be read. This computer cannot store saves.";
const NOTHING_OPEN: &str = "Nothing was saved. Open a railway and a timetable first.";
const DAMAGED_NAME: &str = "Damaged save";

/// What the dialog is asking about.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Replace { name: String },
    Rename { id: String, name: String },
    Delete { id: String, name: String },
}

struct Listed {
    saves: Vec<SaveRecord>,
    damaged: Vec<DamagedSave>,
}

/// A named save waiting for the engine to send the session as it is now.
struct Waiting {
    request: RequestId,
    session: EntityId,
    id: String,
    name: String,
}

#[derive(Default)]
pub(super) struct Saves {
    open: bool,
    list: Option<Listed>,
    step: Option<Step>,
    busy: bool,
    problem: Option<String>,
    notice: Option<String>,
    /// The save whose lost session has been said, so the next Open goes ahead.
    session_lost_in: Option<String>,
    waiting: Option<Waiting>,
}

fn read_list(store: &SaveStore) -> Result<Listed, SaveError> {
    let mut saves = store.list()?;
    saves.retain(|save| save.id != AUTOSAVE_ID);
    let mut damaged = store.damaged()?;
    damaged.retain(|save| save.id != AUTOSAVE_ID);
    Ok(Listed { saves, damaged })
}

impl Welcome {
    /// Starts the dialog afresh each time it opens.
    pub(super) fn saves_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.app.read(cx).saves_open();
        // why: a session that has gone can no longer answer.
        let session = self.app.read(cx).session().map(Entity::entity_id);
        if let Some(waiting) = &self.saves.waiting
            && Some(waiting.session) != session
        {
            self.write_waiting(cx);
        }
        if open == self.saves.open {
            return;
        }
        self.saves.open = open;
        if !open {
            return;
        }
        self.saves.list = None;
        self.saves.step = None;
        self.saves.problem = None;
        self.saves.notice = None;
        self.saves.session_lost_in = None;
        self.name.update(cx, |name, cx| {
            name.set_value("", window, cx);
            name.focus(window, cx);
        });
        self.refresh(cx);
    }

    /// Does `job` off the main thread and gives what comes of it to `then`.
    fn file_work<R: Send + 'static>(
        &mut self,
        job: impl FnOnce(&SaveStore) -> R + Send + 'static,
        then: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(saver) = self.saver(cx) else {
            self.saves.busy = false;
            self.saves.problem = Some(NO_STORE.to_owned());
            cx.notify();
            return;
        };
        let done = saver.update(cx, |saver, cx| saver.files(cx, job));
        cx.spawn(async move |this, cx| {
            let Ok(done) = done.await else { return };
            // why: this fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                then(this, done, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.file_work(
            read_list,
            |this, listed, _| match listed {
                Ok(listed) => this.saves.list = Some(listed),
                Err(error) => this.saves.problem = Some(error.to_string()),
            },
            cx,
        );
    }

    /// why: one at a time, so a second click cannot start a write or a question over the first.
    fn start(&mut self, cx: &mut Context<Self>) -> bool {
        if self.saves.busy {
            return false;
        }
        self.saves.busy = true;
        self.saves.problem = None;
        self.saves.notice = None;
        cx.notify();
        true
    }

    fn failed(&mut self, error: impl ToString, cx: &mut Context<Self>) {
        self.saves.busy = false;
        self.saves.problem = Some(error.to_string());
        cx.notify();
    }

    pub(super) fn name_edited(&mut self, cx: &mut Context<Self>) {
        if matches!(self.saves.step, Some(Step::Replace { .. })) {
            self.saves.step = None;
            cx.notify();
        }
    }

    pub(super) fn save_typed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let typed = self.name.read(cx).value();
        self.save_as(typed.to_string(), false, cx);
    }

    fn save_as(&mut self, typed: String, replace: bool, cx: &mut Context<Self>) {
        if !self.start(cx) {
            return;
        }
        let name = match checked_name(&typed) {
            Ok(name) => name.to_owned(),
            Err(error) => return self.failed(error, cx),
        };
        let wanted = name.clone();
        // why: read from the folder, not the list on screen, because another copy of the app may have saved since.
        self.file_work(
            move |store| store.named(&wanted),
            move |this, existing, cx| match existing {
                Err(error) => this.failed(error, cx),
                Ok(Some(_)) if !replace => {
                    this.saves.busy = false;
                    this.saves.step = Some(Step::Replace { name });
                }
                Ok(existing) => {
                    let id = existing.map_or_else(new_save_id, |save| save.id);
                    this.write_copy(id, name, cx);
                }
            },
            cx,
        );
    }

    /// why: asks the engine for the present moment first, so the save holds it.
    fn write_copy(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let offered = self
            .saver(cx)
            .is_some_and(|saver| saver.read(cx).boot_offer().is_some());
        let session = self.app.read(cx).session().cloned();
        if let Some(session) = session.filter(|_| !offered) {
            let request = session.update(cx, |session, _| session.refresh_snapshot());
            if let Some(request) = request {
                self.saves.waiting = Some(Waiting {
                    request,
                    session: session.entity_id(),
                    id,
                    name,
                });
                return;
            }
        }
        self.write_now(id, name, cx);
    }

    pub(super) fn snapshot_ready(&mut self, request: RequestId, cx: &mut Context<Self>) {
        if self
            .saves
            .waiting
            .as_ref()
            .is_some_and(|waiting| waiting.request == request)
        {
            self.write_waiting(cx);
        }
    }

    fn write_waiting(&mut self, cx: &mut Context<Self>) {
        if let Some(waiting) = self.saves.waiting.take() {
            self.write_now(waiting.id, waiting.name, cx);
        }
    }

    fn write_now(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let present = self.saver(cx).and_then(|saver| saver.read(cx).present(cx));
        let Some(present) = present else {
            return self.failed(NOTHING_OPEN, cx);
        };
        let saved = name.clone();
        self.file_work(
            move |store| {
                store.write(&id, &name, |_| {
                    SaveContents::new(
                        AppMode::Operate,
                        present.session_failed,
                        present.snapshot,
                        Some(present.documents),
                    )
                })
            },
            move |this, written, cx| match written {
                Ok(_) => {
                    this.saves.busy = false;
                    this.saves.step = None;
                    this.saves.notice = Some(format!("Saved \u{201c}{saved}\u{201d}."));
                    this.refresh(cx);
                }
                Err(error) => this.failed(error, cx),
            },
            cx,
        );
    }

    pub(super) fn rename_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Step::Rename { id, .. }) = self.saves.step.clone() else {
            return;
        };
        let typed = self.new_name.read(cx).value().to_string();
        if !self.start(cx) {
            return;
        }
        self.name.update(cx, |name, cx| name.focus(window, cx));
        self.file_work(
            move |store| store.rename(&id, &typed),
            |this, renamed, cx| match renamed {
                Ok(()) => {
                    this.saves.busy = false;
                    this.saves.step = None;
                    this.refresh(cx);
                }
                Err(error) => this.failed(error, cx),
            },
            cx,
        );
    }

    fn delete(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.start(cx) {
            return;
        }
        self.name.update(cx, |name, cx| name.focus(window, cx));
        self.file_work(
            move |store| store.delete(&id),
            move |this, deleted, cx| match deleted {
                Ok(()) => {
                    this.saves.busy = false;
                    this.saves.step = None;
                    this.saves.notice = Some(format!("Deleted \u{201c}{name}\u{201d}."));
                    this.refresh(cx);
                }
                Err(error) => this.failed(error, cx),
            },
            cx,
        );
    }

    /// why: everything that can fail does so here, before a running session is given up for a save that will not load.
    fn open_save(&mut self, save: SaveRecord, cx: &mut Context<Self>) {
        if !self.start(cx) {
            return;
        }
        self.saves.step = None;
        let id = save.id.clone();
        self.file_work(
            move |store| store.read(&id),
            move |this, read, cx| {
                let opened = match read {
                    Ok(opened) => opened,
                    Err(error) => return this.failed(error, cx),
                };
                this.saves.busy = false;
                if opened.session_lost() && this.saves.session_lost_in.as_ref() != Some(&save.id) {
                    this.saves.session_lost_in = Some(save.id);
                    this.saves.problem = Some(session_lost_message(&save.name));
                    return;
                }
                // why: closed while it was being read, so there is nowhere left to ask.
                if this.app.read(cx).saves_open() {
                    this.app.update(cx, |app, cx| app.resume(opened, cx));
                }
            },
            cx,
        );
    }

    fn set_step(&mut self, step: Option<Step>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Step::Rename { name, .. }) = &step {
            let name = name.clone();
            self.new_name.update(cx, |input, cx| {
                input.set_value(name, window, cx);
                input.focus(window, cx);
            });
        } else {
            self.name.update(cx, |name, cx| name.focus(window, cx));
        }
        self.saves.step = step;
        cx.notify();
    }

    /// why: Escape backs out of a rename or a question before it closes the dialog.
    pub(super) fn escape_saves(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saves.step.is_some() {
            self.set_step(None, window, cx);
        } else {
            self.close_saves(cx);
        }
    }

    fn close_saves(&mut self, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.set_saves_open(false, cx));
    }

    fn cancel_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("save-cancel")
            .outline()
            .small()
            .label("Cancel")
            .on_click(cx.listener(|this, _, window, cx| this.set_step(None, window, cx)))
    }

    fn question(&self, text: String, confirm: Button, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().danger.opacity(0.3))
            .bg(cx.theme().danger.opacity(0.05))
            .child(
                line("save-question", text)
                    .flex_1()
                    .min_w_0()
                    .test_support(),
            )
            .child(self.cancel_button(cx))
            .child(confirm.danger().small())
    }

    fn name_form(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child("Save current work as"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div().flex_1().child(
                            Input::new(&self.name)
                                .small()
                                .aria_label("Save current work as"),
                        ),
                    )
                    .child(
                        Button::new("save-button")
                            .primary()
                            .small()
                            .label("Save")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_typed(window, cx);
                            })),
                    ),
            )
    }

    fn save_row(&self, save: &SaveRecord, cx: &mut Context<Self>) -> Div {
        let row = div().flex().flex_none().items_center().gap_2().p_2();
        match &self.saves.step {
            Some(Step::Rename { id, name }) if *id == save.id => {
                return row.child(
                    div()
                        .flex()
                        .flex_1()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            line("rename-label", format!("New name for {name}"))
                                .text_color(cx.theme().muted_foreground)
                                .test_support(),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().child(Input::new(&self.new_name).small()))
                                .child(self.cancel_button(cx))
                                .child(
                                    Button::new("rename-button")
                                        .primary()
                                        .small()
                                        .label("Rename")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.rename_typed(window, cx);
                                        })),
                                ),
                        ),
                );
            }
            Some(Step::Delete { id, name }) if *id == save.id => {
                return row.child(self.delete_question(id, name, cx));
            }
            _ => {}
        }
        let detail = format!(
            "{} \u{b7} saved {}",
            save.mode.label(),
            saved_at(save.updated_at)
        );
        let (open, rename, delete) = (save.clone(), save.clone(), save.clone());
        let named = |verb: &str| SharedString::from(format!("{verb} {}", save.name));
        row.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    line(named("Save"), save.name.clone())
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .test_support(),
                )
                .child(div().text_color(cx.theme().muted_foreground).child(detail)),
        )
        .child(
            Button::new(named("Open"))
                .outline()
                .small()
                .label("Open")
                .on_click(cx.listener(move |this, _, _, cx| this.open_save(open.clone(), cx))),
        )
        .child(
            Button::new(named("Rename"))
                .ghost()
                .small()
                .icon(Lucide::Pencil)
                .tooltip("Rename")
                .on_click(cx.listener(move |this, _, window, cx| {
                    let step = Step::Rename {
                        id: rename.id.clone(),
                        name: rename.name.clone(),
                    };
                    this.set_step(Some(step), window, cx);
                })),
        )
        .child(self.delete_button(named("Delete"), delete.id, delete.name, cx))
    }

    fn delete_button(
        &self,
        element: SharedString,
        id: String,
        name: String,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(element)
            .ghost()
            .small()
            .icon(Lucide::Trash)
            .tooltip("Delete")
            .on_click(cx.listener(move |this, _, window, cx| {
                let step = Step::Delete {
                    id: id.clone(),
                    name: name.clone(),
                };
                this.set_step(Some(step), window, cx);
            }))
    }

    fn delete_question(&self, id: &str, name: &str, cx: &mut Context<Self>) -> Div {
        let (id, deleted) = (id.to_owned(), name.to_owned());
        let confirm = Button::new("save-delete")
            .label("Delete")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.delete(id.clone(), deleted.clone(), window, cx);
            }));
        self.question(format!("Delete \u{201c}{name}\u{201d}?"), confirm, cx)
    }

    fn damaged_row(&self, at: usize, save: &DamagedSave, cx: &mut Context<Self>) -> Div {
        let row = div().flex().flex_none().items_center().gap_2().p_2();
        if let Some(Step::Delete { id, name }) = &self.saves.step
            && *id == save.id
        {
            return row.child(self.delete_question(id, name, cx));
        }
        let element = SharedString::from(format!("Delete {DAMAGED_NAME} {}", at + 1));
        row.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(DAMAGED_NAME),
                )
                .child(
                    line(format!("damaged {}", at + 1), save.problem.to_string())
                        .text_color(cx.theme().danger)
                        .test_support(),
                ),
        )
        .child(self.delete_button(element, save.id.clone(), DAMAGED_NAME.to_owned(), cx))
    }

    fn save_list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let listed = self.saves.list.as_ref()?;
        if listed.saves.is_empty() && listed.damaged.is_empty() {
            return Some(
                line("no-saves", "You have no saves yet.")
                    .text_color(cx.theme().muted_foreground)
                    .test_support()
                    .into_any_element(),
            );
        }
        let border = cx.theme().border;
        let mut rows: Vec<Div> = listed
            .saves
            .iter()
            .map(|save| self.save_row(save, cx))
            .collect();
        for (at, save) in listed.damaged.iter().enumerate() {
            rows.push(self.damaged_row(at, save, cx));
        }
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(at, row)| row.when(at > 0, |row| row.border_t_1().border_color(border)));
        Some(
            div()
                .id("save-list")
                .flex()
                .flex_col()
                .max_h(px(288.))
                .overflow_y_scroll()
                .rounded_md()
                .border_1()
                .border_color(border)
                .children(rows)
                .into_any_element(),
        )
    }

    pub(super) fn saves_dialog(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let replace = match &self.saves.step {
            Some(Step::Replace { name }) => {
                let text = format!("There is already a save called \u{201c}{name}\u{201d}.");
                let name = name.clone();
                let confirm = Button::new("save-replace").label("Replace").on_click(
                    cx.listener(move |this, _, _, cx| this.save_as(name.clone(), true, cx)),
                );
                Some(div().flex().child(self.question(text, confirm, cx)))
            }
            Some(Step::Rename { .. } | Step::Delete { .. }) | None => None,
        };
        let loading = self.saves.list.is_none() && self.saves.problem.is_none();
        let status = if loading {
            Some("Reading your saves\u{2026}".to_owned())
        } else if self.saves.busy {
            Some("Working\u{2026}".to_owned())
        } else {
            None
        };
        let working = status.is_some();
        let status = status.or_else(|| self.saves.notice.clone()).map(|text| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(muted)
                .children(working.then(|| Spinner::new().small()))
                .child(line("save-status", text).test_support())
        });
        let problem = self
            .saves
            .problem
            .clone()
            .or_else(|| self.app.read(cx).problem().map(ToString::to_string));
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .child("Saves"),
                    )
                    .child(div().text_color(muted).child(DESCRIPTION)),
            )
            .child(
                Button::new("saves-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .on_click(cx.listener(|this, _, _, cx| this.close_saves(cx))),
            );
        let card = card(512., cx)
            .id("saves")
            .aria_label("Saves")
            .child(header)
            .child(self.name_form(cx))
            .children(replace)
            .children(self.save_list(cx))
            .children(problem.map(|problem| {
                line("save-problem", problem)
                    .text_color(cx.theme().danger)
                    .test_support()
            }))
            .children(status)
            .test_support();
        backdrop("saves-backdrop", card)
    }
}
