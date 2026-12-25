//! What the analysis of the timetable found.

mod minutes;
mod rows;

use std::sync::Arc;

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::*,
    *,
};
use rail_core::timetable::{
    ClashRanges, Timetable, TimetableAnalysis, analyse_timetable, timetable_analysis_file,
};
use rail_editor::{
    Editor,
    timetable::{TimetableEditor, unusable_timetable_reason},
};
use rail_session::{
    documents::OperateBlocked,
    file_stamp::{FileTime, file_stamp},
    timetable_export::{ANALYSIS_CONTENTS, export_file_name},
};

use self::{
    minutes::MinutesBox,
    rows::{Check, Row, rows_of},
};

const LABEL: &str = "Analyse timetable";

/// why: as in RailOS, kept until the app is closed, and not only while the panel is open.
#[derive(Default)]
struct KeptRanges(ClashRanges);

impl Global for KeptRanges {}

fn kept_ranges(cx: &App) -> ClashRanges {
    cx.try_global::<KeptRanges>()
        .map_or_else(ClashRanges::default, |kept| kept.0)
}

/// An analysis, and what it was made from, which shows when it is out of date.
struct Analysed {
    analysis: TimetableAnalysis,
    timetable: Arc<Timetable>,
    load_count: u64,
    revision: u64,
    rows: Vec<Row>,
}

pub struct AnalysisPanel {
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
    /// `None` until run, once closed, and once another timetable is loaded.
    analysed: Option<Analysed>,
    list: ListState,
    arrivals: MinutesBox,
    departures: MinutesBox,
}

impl AnalysisPanel {
    pub fn new(
        timetable: Entity<TimetableEditor>,
        railway: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&timetable, |this, timetable, cx| {
            // why: its services are not those of the timetable now loaded.
            let loaded = timetable.read(cx).load_count();
            this.analysed.take_if(|run| run.load_count != loaded);
            cx.notify();
        })
        .detach();
        cx.observe(&railway, |_, _, cx| cx.notify()).detach();
        Self {
            timetable,
            railway,
            analysed: None,
            list: ListState::new(0, ListAlignment::Top, px(500.)),
            arrivals: MinutesBox::new(Check::Arrivals, window, cx),
            departures: MinutesBox::new(Check::Departures, window, cx),
        }
    }

    /// The button that runs the analysis, for the panel's header.
    pub fn button(&self, cx: &mut Context<Self>) -> AnyElement {
        self.run_button("analyse-timetable", cx)
            .icon(Lucide::TextSearch)
            .accessibility_label(LABEL)
            .into_any_element()
    }

    /// why: what is analysed must be fit to run: a finished railway and a timetable with no errors.
    fn blocked(&self, cx: &App) -> Option<String> {
        let report = self.railway.read(cx).report();
        if !report.complete {
            let why = if report.total == 0 {
                OperateBlocked::NoRailway
            } else {
                OperateBlocked::Unfinished
            };
            return Some(why.to_string());
        }
        let timetable = self.timetable.read(cx);
        unusable_timetable_reason(timetable.timetable(), timetable.issues()).map(str::to_owned)
    }

    fn run_button(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        let blocked = self.blocked(cx);
        Button::new(id)
            .ghost()
            .xsmall()
            .flex_none()
            .disabled(blocked.is_some())
            .tooltip(match blocked {
                Some(why) => format!("{LABEL}. {why}."),
                None => LABEL.to_owned(),
            })
            .on_click(cx.listener(|this, _, window, cx| this.run(window, cx)))
    }

    fn run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.blocked(cx).is_some() {
            return;
        }
        let timetable = self.timetable.read(cx);
        let load_count = timetable.load_count();
        let timetable = Arc::clone(timetable.timetable());
        let railway = self.railway.read(cx);
        let ranges = kept_ranges(cx);
        let analysis = analyse_timetable(&timetable, railway.map(), ranges);
        let revision = railway.revision();
        let rows = rows_of(&analysis);
        // why: run again, the list stays where the player has scrolled it to.
        let top = self
            .analysed
            .as_ref()
            .map(|_| self.list.logical_scroll_top());
        self.list.reset(rows.len());
        match top {
            Some(top) => self.list.scroll_to(top),
            None => {
                self.arrivals.show(ranges.arrivals, window, cx);
                self.departures.show(ranges.departures, window, cx);
            }
        }
        self.analysed = Some(Analysed {
            analysis,
            timetable,
            load_count,
            revision,
            rows,
        });
        cx.notify();
    }

    /// why: runs again at once if it can, so the results match the numbers beside them.
    fn set_minutes(
        &mut self,
        check: Check,
        minutes: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut ranges = kept_ranges(cx);
        match check {
            Check::Arrivals => ranges.arrivals = minutes,
            Check::Departures => ranges.departures = minutes,
        }
        cx.set_global(KeptRanges(ranges));
        cx.notify();
        self.run(window, cx);
    }

    fn out_of_date(&self, run: &Analysed, cx: &App) -> bool {
        let ranges = kept_ranges(cx);
        !Arc::ptr_eq(&run.timetable, self.timetable.read(cx).timetable())
            || run.revision != self.railway.read(cx).revision()
            || run.analysis.arrivals.within_minutes != ranges.arrivals
            || run.analysis.departures.within_minutes != ranges.departures
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(run) = &self.analysed else {
            return;
        };
        if self.out_of_date(run, cx) {
            return;
        }
        let saved = SaveAnalysis {
            file_name: export_file_name(
                run.timetable.title.as_deref(),
                "csv",
                ANALYSIS_CONTENTS,
                &file_stamp(&FileTime::now()),
            ),
            text: timetable_analysis_file(&run.analysis, &run.timetable),
        };
        cx.emit(saved);
    }

    fn header(&self, out_of_date: bool, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .py_0p5()
            .pl_2()
            .pr_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Analysis"),
            )
            .child(
                Button::new("save-analysis")
                    .ghost()
                    .xsmall()
                    .flex_none()
                    .icon(Lucide::Save)
                    .accessibility_label("Save analysis")
                    .disabled(out_of_date)
                    .tooltip(if out_of_date {
                        "Save analysis. It is out of date, so run it again first."
                    } else {
                        "Save analysis as a CSV file"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
            .child(
                Button::new("close-analysis")
                    .ghost()
                    .xsmall()
                    .flex_none()
                    .icon(IconName::Close)
                    .accessibility_label("Close analysis")
                    .tooltip("Close analysis")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.analysed = None;
                        cx.notify();
                    })),
            )
    }

    fn stale(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const TEXT: &str = "Out of date: the timetable, railway or minutes have changed.";
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .py_0p5()
            .pl_2()
            .pr_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_color(cx.theme().warning)
            .child(
                div()
                    .id("analysis-stale")
                    .aria_label(TEXT)
                    .flex_1()
                    .min_w_0()
                    .child(TEXT)
                    .test_support(),
            )
            .child(self.run_button("analyse-again", cx).label("Run again"))
    }
}

/// A file the player has asked for.
pub struct SaveAnalysis {
    pub file_name: String,
    pub text: String,
}

impl EventEmitter<SaveAnalysis> for AnalysisPanel {}

impl Render for AnalysisPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(run) = &self.analysed else {
            return div().into_any_element();
        };
        let out_of_date = self.out_of_date(run, cx);
        let panel = cx.entity();
        let body = list(self.list.clone(), move |at, _, cx| {
            panel.read(cx).row(at, cx)
        })
        .with_sizing_behavior(ListSizingBehavior::Infer)
        .min_h_0()
        .pb_1();
        div()
            .id("timetable-analysis")
            .aria_label("Timetable analysis")
            .flex_none()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .max_h(relative(0.4))
            .border_t_1()
            .border_color(cx.theme().border)
            .text_size(px(10.))
            .line_height(px(14.))
            .child(self.header(out_of_date, cx))
            .children(out_of_date.then(|| self.stale(cx)))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .child(body)
                    .vertical_scrollbar(&self.list),
            )
            .test_support()
            .into_any_element()
    }
}
