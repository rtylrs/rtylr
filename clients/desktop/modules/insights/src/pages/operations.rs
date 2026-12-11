use crate::{data, ui};
use rtylr_api::contracts::insights::operation::v1::{
    GetHeadcountMetricsQuery, GetOperationsSummaryResponse, GetShiftMetricsQuery,
    GetTimeOffMetricsQuery, GetUtilizationQuery, HeadcountMetrics, OperationServiceClient,
    ShiftMetrics, TimeOffMetrics, UtilizationMetrics,
};
use rtylr_ui::prelude::*;

pub struct OperationsPage {
    kpis: Loadable<GetOperationsSummaryResponse>,
    headcount: Loadable<HeadcountMetrics>,
    shifts: Loadable<ShiftMetrics>,
    time_off: Loadable<TimeOffMetrics>,
    utilization: Loadable<UtilizationMetrics>,
    tasks: [Option<Task<()>>; 5],
}

impl OperationsPage {
    pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            kpis: Loadable::Loading,
            headcount: Loadable::Loading,
            shifts: Loadable::Loading,
            time_off: Loadable::Loading,
            utilization: Loadable::Loading,
            tasks: Default::default(),
        };
        this.load_kpis(cx);
        this.load_headcount(cx);
        this.load_shifts(cx);
        this.load_time_off(cx);
        this.load_utilization(cx);
        this
    }

    fn load_kpis(&mut self, cx: &mut Context<Self>) {
        self.kpis = Loadable::Loading;
        self.tasks[0] = Some(spawn_api(
            cx,
            |c| OperationServiceClient(c).get_operations_summary(),
            |v, r, _| v.kpis = r.into(),
        ));
    }

    fn load_headcount(&mut self, cx: &mut Context<Self>) {
        self.headcount = Loadable::Loading;
        let period = data::period();
        self.tasks[1] = Some(spawn_api(
            cx,
            move |c| {
                OperationServiceClient(c).get_headcount_metrics(&GetHeadcountMetricsQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.headcount = r.map(|r| r.metrics).into(),
        ));
    }

    fn load_shifts(&mut self, cx: &mut Context<Self>) {
        self.shifts = Loadable::Loading;
        let period = data::period();
        self.tasks[2] = Some(spawn_api(
            cx,
            move |c| {
                OperationServiceClient(c).get_shift_metrics(&GetShiftMetricsQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.shifts = r.map(|r| r.metrics).into(),
        ));
    }

    fn load_time_off(&mut self, cx: &mut Context<Self>) {
        self.time_off = Loadable::Loading;
        let period = data::period();
        self.tasks[3] = Some(spawn_api(
            cx,
            move |c| {
                OperationServiceClient(c).get_time_off_metrics(&GetTimeOffMetricsQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.time_off = r.map(|r| r.metrics).into(),
        ));
    }

    fn load_utilization(&mut self, cx: &mut Context<Self>) {
        self.utilization = Loadable::Loading;
        let period = data::period();
        self.tasks[4] = Some(spawn_api(
            cx,
            move |c| {
                OperationServiceClient(c).get_utilization(&GetUtilizationQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.utilization = r.map(|r| r.metrics).into(),
        ));
    }
}

fn half(title: String, body: AnyElement, cx: &App) -> Div {
    ui::section(title, body, cx)
        .w_auto()
        .flex_1()
        .min_w(px(320.))
}

impl Render for OperationsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = widgets::page_header(t("insights.operations.title"), None, vec![], cx);
        if let Some(e) = self.kpis.error() {
            let body =
                widgets::error_state(e, cx.listener(|this, _, _, cx| this.load_kpis(cx)), cx);
            return widgets::page("insights-operations", header, body.into_any_element());
        }
        let kpis = widgets::loadable(
            &self.kpis,
            cx.listener(|this, _, _, cx| this.load_kpis(cx)),
            |k| {
                ui::grid(
                    vec![
                        ui::kpi(
                            t("insights.operations.kpis.activeStaff"),
                            data::count(k.active_staff.0),
                            IconName::Users,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.operations.kpis.shiftsThisWeek"),
                            data::count(k.shifts_this_week.0),
                            IconName::Calendar,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.operations.kpis.pendingTimeOff"),
                            data::count(k.pending_time_off.0),
                            IconName::Clock,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.operations.kpis.openLeaveRequests"),
                            data::count(k.open_leave_requests.0),
                            IconName::Activity,
                            None,
                            None,
                            cx,
                        ),
                    ],
                    cx,
                )
                .into_any_element()
            },
            cx,
        );
        let headcount = widgets::loadable(
            &self.headcount,
            cx.listener(|this, _, _, cx| this.load_headcount(cx)),
            |h| {
                let delta = (h.hired_this_period - h.departed_this_period) as i64;
                let color = if delta >= 0 {
                    cx.theme().success
                } else {
                    cx.theme().danger
                };
                h_flex()
                    .flex_row_dir(cx)
                    .items_baseline()
                    .gap_3()
                    .child(
                        div()
                            .text_3xl()
                            .font_bold()
                            .child(data::count(h.current as i64)),
                    )
                    .child(div().text_xs().text_color(color).child(t_args(
                        "desktopInsights.operations.monthOverMonth",
                        &[("value", &data::signed_percent(h.turnover_rate))],
                    )))
                    .into_any_element()
            },
            cx,
        );
        let utilization = widgets::loadable(
            &self.utilization,
            cx.listener(|this, _, _, cx| this.load_utilization(cx)),
            |u| {
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_3xl()
                            .font_bold()
                            .text_start(cx)
                            .child(format::percent(u.avg_utilization, 1)),
                    )
                    .child(widgets::muted(
                        format!(
                            "{} / {} {}",
                            format::number(u.total_hours, 1),
                            format::number(u.available_hours, 1),
                            t("insights.operations.hours")
                        ),
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        );
        let shifts = widgets::loadable(
            &self.shifts,
            cx.listener(|this, _, _, cx| this.load_shifts(cx)),
            |s| {
                v_flex()
                    .child(widgets::key_value(
                        t("insights.operations.scheduled"),
                        data::count(s.total_shifts as i64),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("insights.operations.completed"),
                        data::count(s.covered as i64),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("insights.operations.noShows"),
                        data::count(s.missed as i64),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("insights.operations.completion"),
                        format::percent(s.coverage_rate, 1),
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        );
        let time_off = widgets::loadable(
            &self.time_off,
            cx.listener(|this, _, _, cx| this.load_time_off(cx)),
            |o| {
                v_flex()
                    .child(widgets::key_value(
                        t("insights.operations.pending"),
                        data::count(o.pending as i64),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("insights.operations.approved"),
                        data::count(o.approved as i64),
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        );
        widgets::page(
            "insights-operations",
            header,
            v_flex()
                .gap_5()
                .child(kpis)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_4()
                        .items_start()
                        .child(half(t("insights.operations.headcount"), headcount, cx))
                        .child(half(t("insights.operations.utilization"), utilization, cx)),
                )
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_4()
                        .items_start()
                        .child(half(t("insights.operations.shifts"), shifts, cx))
                        .child(half(t("insights.operations.timeOff"), time_off, cx)),
                )
                .into_any_element(),
        )
    }
}
