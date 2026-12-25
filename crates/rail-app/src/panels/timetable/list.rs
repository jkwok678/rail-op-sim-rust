//! The list of services and comments, with its toolbar and its order.

mod rows;
mod toolbar;

use std::{collections::BTreeMap, sync::Arc};

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, IndexPath, Sizable as _,
        button::Button,
        scroll::ScrollableElement as _,
        searchable_list::SearchableVec,
        select::{Select, SelectEvent, SelectState},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::RailMap,
    timetable::{ServiceOrder, Severity, Timetable},
};
use rail_editor::{Editor, timetable::TimetableEditor};

use self::rows::Row;

const WIDTH: Pixels = px(192.);

const ORDERS: [(ServiceOrder, &str); 3] = [
    (ServiceOrder::Timetable, "Timetable order"),
    (ServiceOrder::Reference, "By reference"),
    (ServiceOrder::Time, "By time"),
];

type Orders = SearchableVec<SharedString>;

pub struct ServiceList {
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
    /// What `rows` was made from.
    seen: Option<(Arc<Timetable>, ServiceOrder)>,
    rows: Vec<Row>,
    /// How many errors each headcode has.
    errors: BTreeMap<String, usize>,
    /// The place and headcode of the selected row last scrolled to.
    scrolled_to: Option<(usize, Option<SharedString>)>,
    scroll: UniformListScrollHandle,
    order: Entity<SelectState<Orders>>,
    _subscriptions: [Subscription; 2],
}

impl ServiceList {
    pub fn new(
        timetable: Entity<TimetableEditor>,
        railway: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let labels: Vec<SharedString> = ORDERS.iter().map(|(_, label)| (*label).into()).collect();
        let order = cx.new(|cx| {
            SelectState::new(Orders::new(labels), Some(IndexPath::default()), window, cx)
        });
        let followed = cx.observe_in(&timetable, window, |this, _, window, cx| {
            this.follow(window, cx);
        });
        let chosen = cx.subscribe(&order, |this, _, event: &SelectEvent<Orders>, cx| {
            let SelectEvent::Confirm(Some(chosen)) = event else {
                return;
            };
            if let Some((order, _)) = ORDERS.iter().find(|(_, label)| chosen == label) {
                this.edit(cx, |timetable, _| timetable.set_service_order(*order));
            }
        });
        let mut this = Self {
            timetable,
            railway,
            seen: None,
            rows: Vec::new(),
            errors: BTreeMap::new(),
            scrolled_to: None,
            scroll: UniformListScrollHandle::new(),
            order,
            _subscriptions: [followed, chosen],
        };
        this.follow(window, cx);
        this
    }

    fn edit(&self, cx: &mut App, edit: impl FnOnce(&mut TimetableEditor, Option<&RailMap>)) {
        let map = Arc::clone(self.railway.read(cx).map());
        self.timetable.update(cx, |timetable, cx| {
            edit(timetable, Some(&map));
            cx.notify();
        });
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.timetable.read(cx);
        let order = editor.service_order();
        self.errors.clear();
        for issue in editor.issues() {
            if issue.severity == Severity::Error
                && let Some(reference) = &issue.service_ref
            {
                *self.errors.entry(reference.clone()).or_default() += 1;
            }
        }
        let timetable = editor.timetable();
        let same = self
            .seen
            .as_ref()
            .is_some_and(|(seen, by)| Arc::ptr_eq(seen, timetable) && *by == order);
        if !same {
            self.rows = rows::rows_of(timetable, order);
            self.seen = Some((Arc::clone(timetable), order));
        }

        let selected = self
            .rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.is_selected(editor))
            .map(|(index, row)| (index, row.reference.clone()));
        // why: only a change scrolls, so the player's own scrolling is not fought.
        if selected != self.scrolled_to {
            if let Some((index, _)) = &selected {
                self.scroll.scroll_to_item(*index, ScrollStrategy::Nearest);
            }
            self.scrolled_to = selected;
        }

        if let Some((_, label)) = ORDERS.iter().find(|(known, _)| *known == order) {
            let label = SharedString::from(*label);
            self.order.update(cx, |select, cx| {
                if select.selected_value() != Some(&label) {
                    select.set_selected_value(&label, window, cx);
                }
            });
        }
        cx.notify();
    }

    fn order_choice(&self, cx: &mut Context<Self>) -> Div {
        let sorted = self.timetable.read(cx).service_order() != ServiceOrder::Timetable;
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Select::new(&self.order)
                    .id("service-order")
                    .accessibility_label("Order of services")
                    .small()
                    .w_full(),
            )
            .when(sorted, |this| {
                this.child(
                    Button::new("keep-order")
                        .outline()
                        .xsmall()
                        .label("Keep this order")
                        .tooltip("Make this the timetable order")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit(cx, TimetableEditor::keep_service_order);
                        })),
                )
            })
    }

    fn add_buttons(&self, cx: &mut Context<Self>) -> Div {
        let add = |id: &'static str, label: &'static str| {
            Button::new(id)
                .outline()
                .xsmall()
                .icon(Lucide::Plus)
                .label(label)
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .child(
                add("add-service", "Add a service").on_click(cx.listener(|this, _, _, cx| {
                    this.edit(cx, |timetable, map| {
                        timetable.add_service(map, None);
                    });
                })),
            )
            .child(
                add("add-comment", "Add a comment").on_click(cx.listener(|this, _, _, cx| {
                    this.edit(cx, TimetableEditor::add_comment);
                })),
            )
    }
}

impl Render for ServiceList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = uniform_list("services", self.rows.len(), cx.processor(Self::entry_rows))
            .track_scroll(&self.scroll)
            .size_full();
        div()
            .id("service-list")
            .flex_none()
            .w(WIDTH)
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(cx.theme().border)
            .text_xs()
            .child(self.toolbar(cx))
            .child(self.order_choice(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .vertical_scrollbar(&self.scroll),
            )
            .child(self.add_buttons(cx))
            .test_support()
    }
}
