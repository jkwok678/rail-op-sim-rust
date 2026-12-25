//! The train menu and the dialogs of a session.

mod menu;
mod modal;

use gpui_kit::{
    component::input::{InputEvent, InputState},
    prelude::*,
    *,
};
use rail_session::{
    dialog_text::{MessageDialog, message_dialog},
    session::{Session, TrainDialogKind, TrainDialogState, TrainMenuState},
    shortcuts::ShortcutId,
    train_dialogs::{ActionChoice, NOTE_PLACEHOLDER, dialog_choices, dialog_command, note_command},
    train_menu::{MenuKey, TrainMenuAction, TrainMenuItem, train_menu_action, train_menu_items},
};
use rail_sim::{
    types::{SimCommand, TrainId},
    view_types::TrainView,
};

use crate::{
    commands::{Command, Pan, Run},
    map_view::MapView,
    shell::AppModel,
};

/// Every item a menu can hold, which is what one focus handle each is kept for.
const MENU_ITEMS: usize = 14;

/// What is on top, which is what has the focus.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    Menu(TrainMenuState),
    Train(TrainDialogState),
    Lock,
    Message(i64),
}

/// What a train's dialog holds while it is open. A message over it leaves this alone.
struct TrainForm {
    of: TrainDialogState,
    /// The chosen action, and whether it is its departure.
    picked: Option<(usize, bool)>,
    note: Option<Entity<InputState>>,
    /// why: the note is taken up again if the train's own changes under the dialog.
    note_seen: Option<String>,
    scroll: ScrollHandle,
    _submit: Option<Subscription>,
}

pub struct Dialogs {
    session: Entity<Session>,
    shown: Option<Shown>,
    form: Option<TrainForm>,
    /// The box that is on top.
    focus: FocusHandle,
    /// What had the focus before anything was shown.
    before: Option<FocusHandle>,
    close: FocusHandle,
    cancel: FocusHandle,
    clear: FocusHandle,
    confirm: FocusHandle,
    items: [FocusHandle; MENU_ITEMS],
    rows: Vec<FocusHandle>,
}

fn train_in(session: &Session, id: TrainId) -> Option<&TrainView> {
    session
        .view
        .as_deref()?
        .trains
        .iter()
        .find(|train| train.id == id)
}

fn message_of(session: &Session) -> Option<MessageDialog> {
    message_dialog(session.view.as_deref())
}

fn choices(session: &Session, of: TrainDialogState) -> Vec<ActionChoice> {
    let rows = session
        .timetables
        .get(&of.train_id)
        .map_or(&[][..], Vec::as_slice);
    train_in(session, of.train_id)
        .and_then(|train| dialog_choices(of.kind, train, rows))
        .unwrap_or_default()
}

fn menu_items(session: &Session, train: &TrainView) -> Vec<TrainMenuItem> {
    let rows = session.timetables.get(&train.id).map_or(0, Vec::len);
    train_menu_items(train, rows)
}

fn wanted(session: &Session) -> Option<Shown> {
    let present = |id| train_in(session, id).is_some();
    if let Some(message) = message_of(session) {
        return Some(Shown::Message(message.id));
    }
    if session.lock_prompt.is_some() {
        return Some(Shown::Lock);
    }
    if let Some(dialog) = session.train_dialog.filter(|d| present(d.train_id)) {
        return Some(Shown::Train(dialog));
    }
    session
        .train_menu
        .filter(|menu| present(menu.train_id))
        .map(Shown::Menu)
}

impl Dialogs {
    /// Made anew for each session, and drawn last over the whole window: give
    /// whatever it shows an absolute position.
    pub fn new(
        session: Entity<Session>,
        _map: Entity<MapView>,
        _app: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&session, window, |this, _, window, cx| {
            this.sync(window, cx)
        })
        .detach();
        let handle = || cx.focus_handle().tab_stop(true);
        let (close, cancel, clear, confirm) = (handle(), handle(), handle(), handle());
        let items = std::array::from_fn(|_| handle());
        let mut dialogs = Self {
            session,
            shown: None,
            form: None,
            focus: cx.focus_handle(),
            before: None,
            close,
            cancel,
            clear,
            confirm,
            items,
            rows: Vec::new(),
        };
        dialogs.sync(window, cx);
        dialogs
    }

    /// Follows the session: what is shown, and where the focus goes with it.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let next = wanted(session);
        let dialog = session
            .train_dialog
            .filter(|d| train_in(session, d.train_id).is_some());
        self.sync_form(dialog, window, cx);
        if next == self.shown {
            if next.is_some() {
                self.keep_focus(window, cx);
                cx.notify();
            }
            return;
        }
        let had = std::mem::replace(&mut self.shown, next);
        if had.is_none() {
            self.before = window.focused(cx);
        }
        match next {
            Some(shown) => self.enter(shown, window, cx),
            None => {
                // why: a click elsewhere that closed the menu has taken the focus where it wants it.
                let ours = self.focus.contains_focused(window, cx)
                    || window.focused(cx).is_none_or(|at| self.holds(&at));
                if let Some(before) = self.before.take().filter(|_| ours) {
                    before.focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    fn holds(&self, handle: &FocusHandle) -> bool {
        [
            &self.focus,
            &self.close,
            &self.cancel,
            &self.clear,
            &self.confirm,
        ]
        .into_iter()
        .chain(&self.items)
        .chain(&self.rows)
        .any(|own| own == handle)
    }

    fn sync_form(
        &mut self,
        dialog: Option<TrainDialogState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.form.as_ref().map(|form| form.of) != dialog {
            self.form = dialog.map(|of| self.new_form(of, window, cx));
        }
        let Some(form) = &mut self.form else {
            return;
        };
        let session = self.session.read(cx);
        let Some(note) = form.note.clone() else {
            return;
        };
        let reminder = train_in(session, form.of.train_id).and_then(|t| t.reminder.clone());
        if reminder != form.note_seen {
            form.note_seen.clone_from(&reminder);
            note.update(cx, |note, cx| {
                note.set_value(reminder.unwrap_or_default(), window, cx);
            });
        }
    }

    fn new_form(
        &mut self,
        of: TrainDialogState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TrainForm {
        let session = self.session.read(cx);
        let picked = choices(session, of)
            .first()
            .map(|c| (c.action, c.departure));
        let reminder = train_in(session, of.train_id).and_then(|t| t.reminder.clone());
        let note = (of.kind == TrainDialogKind::SetReminder).then(|| {
            let value = reminder.clone().unwrap_or_default();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(NOTE_PLACEHOLDER)
                    .default_value(value)
            })
        });
        let submit = note.as_ref().map(|note| {
            cx.subscribe_in(note, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit(cx);
                }
            })
        });
        TrainForm {
            of,
            picked,
            note,
            note_seen: reminder,
            scroll: ScrollHandle::new(),
            _submit: submit,
        }
    }

    /// Puts the focus where a box that has just come up wants it.
    fn enter(&mut self, shown: Shown, window: &mut Window, cx: &mut Context<Self>) {
        match shown {
            Shown::Menu(_) => self.focus.focus(window, cx),
            Shown::Message(_) => self.confirm.focus(window, cx),
            Shown::Lock => self.cancel.focus(window, cx),
            Shown::Train(of) => {
                if let Some(note) = self.form.as_ref().and_then(|form| form.note.clone()) {
                    note.update(cx, |note, cx| note.focus(window, cx));
                    return;
                }
                let count = choices(self.session.read(cx), of).len();
                self.row_handles(count, cx);
                let first = self.rows.first().filter(|_| count > 0);
                first.unwrap_or(&self.cancel).focus(window, cx);
            }
        }
    }

    fn row_handles(&mut self, count: usize, cx: &mut App) {
        while self.rows.len() < count {
            self.rows.push(cx.focus_handle().tab_stop(true));
        }
    }

    /// why: a list shortens as its train carries on, and focus on a line that has gone would leave the box.
    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Shown::Train(of)) = self.shown else {
            return;
        };
        let count = choices(self.session.read(cx), of).len();
        self.row_handles(count, cx);
        if self
            .rows
            .iter()
            .skip(count)
            .any(|row| row.is_focused(window))
        {
            self.focus.focus(window, cx);
        }
    }

    fn act(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Session)) {
        self.session.update(cx, |session, cx| {
            act(session);
            cx.notify();
        });
    }

    /// Escape, the close button and a click beside the box.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        match self.shown {
            None => {}
            Some(Shown::Menu(_)) => self.act(cx, Session::close_train_menu),
            Some(Shown::Train(_)) => self.act(cx, Session::close_train_dialog),
            Some(Shown::Lock) => self.act(cx, Session::keep_route),
            Some(Shown::Message(id)) => self.acknowledge(id, cx),
        }
    }

    fn acknowledge(&mut self, id: i64, cx: &mut Context<Self>) {
        self.act(cx, |session| {
            session.quiet_sim_command(SimCommand::Acknowledge { id });
        });
    }

    /// The command of the open train dialog's confirm button, or `None` while it is disabled.
    fn command(&self, cx: &App) -> Option<SimCommand> {
        let form = self.form.as_ref()?;
        let session = self.session.read(cx);
        let train = train_in(session, form.of.train_id)?;
        let selected = match form.of.kind {
            // why: the web app holds the index chosen, and sends it even once the list has moved past it.
            TrainDialogKind::SkipActions => form.picked.map(|(action, departure)| ActionChoice {
                time: String::new(),
                label: String::new(),
                action,
                departure,
            }),
            _ => choices(session, form.of)
                .into_iter()
                .find(|c| Some((c.action, c.departure)) == form.picked),
        };
        let note = form.note.as_ref().map(|note| note.read(cx).value());
        dialog_command(
            form.of.kind,
            train,
            selected.as_ref(),
            note.as_deref().unwrap_or_default(),
        )
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if let Some(command) = self.command(cx) {
            self.send(command, cx);
        }
    }

    fn clear_note(&mut self, cx: &mut Context<Self>) {
        if let Some(train) = self.form.as_ref().map(|form| form.of.train_id) {
            self.send(note_command(train, ""), cx);
        }
    }

    fn send(&mut self, command: SimCommand, cx: &mut Context<Self>) {
        self.act(cx, |session| {
            session.sim_command(command);
            session.close_train_dialog();
        });
    }

    fn pick(&mut self, action: usize, departure: bool, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.form {
            form.picked = Some((action, departure));
            cx.notify();
        }
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(Shown::Menu(menu)) = self.shown else {
            return;
        };
        let session = self.session.read(cx);
        let Some(train) = train_in(session, menu.train_id) else {
            return;
        };
        let Some(item) = menu_items(session, train).into_iter().nth(at) else {
            return;
        };
        if !item.enabled {
            return;
        }
        let action = train_menu_action(item.id, train);
        let train = menu.train_id;
        self.act(cx, |session| {
            session.close_train_menu();
            match action {
                TrainMenuAction::Command(command) => session.sim_command(command),
                TrainMenuAction::Dialog(kind) => session.open_train_dialog(kind, train),
            }
        });
    }

    /// why: nothing typed at a box may reach the map or the panel behind it, so every
    /// command stops here but those that are about the window itself.
    fn on_run(&mut self, run: &Run, window: &mut Window, cx: &mut Context<Self>) {
        match run.0 {
            Command::Theme(_) | Command::CloseWindow | Command::Minimize | Command::ZoomWindow => {
                cx.propagate();
            }
            Command::Key(ShortcutId::Escape) => self.cancel(cx),
            Command::Pan(Pan::Up) => self.step(MenuKey::Up, window, cx),
            Command::Pan(Pan::Down) => self.step(MenuKey::Down, window, cx),
            // why: Home is the key of the map's home view.
            Command::Key(ShortcutId::GoHome) => self.step(MenuKey::Home, window, cx),
            _ => {}
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "end" && !event.keystroke.modifiers.modified() {
            self.step(MenuKey::End, window, cx);
        }
    }

    /// Moves the focus about the menu.
    fn step(&mut self, key: MenuKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Shown::Menu(menu)) = self.shown else {
            return;
        };
        let session = self.session.read(cx);
        let Some(train) = train_in(session, menu.train_id) else {
            return;
        };
        let items = menu_items(session, train);
        let current = self.items.iter().position(|item| item.is_focused(window));
        let next = rail_session::train_menu::next_menu_item(&items, current, key);
        if let Some(handle) = next.and_then(|at| self.items.get(at)) {
            handle.focus(window, cx);
        }
    }
}

impl Render for Dialogs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.shown {
            None => div().absolute().into_any_element(),
            Some(Shown::Menu(menu)) => self.menu(menu, cx),
            Some(Shown::Train(_)) => self.train_dialog(window, cx),
            Some(Shown::Lock) => self.lock_dialog(cx),
            Some(Shown::Message(_)) => self.message(cx),
        }
    }
}
