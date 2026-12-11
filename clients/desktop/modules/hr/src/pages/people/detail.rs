//! `/hr/employees/:id` (web `EmployeeDetail`): personal, employment and
//! document tabs.

use super::{can_view_compensation, contract_label, info_row, pay_label, status_label};
use crate::api::people::{self as api, Employee, EmployeeDocument};
use crate::config::gated;
use crate::logic;
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use rtylr_ui::prelude::*;

pub fn employee_detail(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |m, _, cx| {
        let id = m.id("id");
        cx.new(|cx| EmployeeDetail::new(id, cx)).into()
    })
}

const EXPIRY_WARNING_DAYS: i64 = 14;

/// Whole-day comparison so a document expiring today still counts as valid.
pub fn expiring_or_expired(expiry: &str, today: jiff::civil::Date) -> bool {
    logic::parse_date(expiry).is_some_and(|d| d <= logic::add_days(today, EXPIRY_WARNING_DAYS))
}

pub fn is_expired(expiry: &str, today: jiff::civil::Date) -> bool {
    logic::parse_date(expiry).is_some_and(|d| d < today)
}

struct EmployeeDetail {
    id: Option<i64>,
    data: Loadable<Employee>,
    docs: Loadable<Vec<EmployeeDocument>>,
    tab: usize,
    _task: Option<Task<()>>,
    _docs_task: Option<Task<()>>,
}

impl EmployeeDetail {
    fn new(id: Option<i64>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            id,
            data: Loadable::Idle,
            docs: Loadable::Idle,
            tab: 0,
            _task: None,
            _docs_task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id else {
            self.data = Loadable::Failed(ApiError::NotFound(None));
            return;
        };
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(
            cx,
            move |c| api::get_employee(c, id),
            |this, r, _| this.data = r.into(),
        ));
    }

    fn load_docs(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id else { return };
        self.docs = Loadable::Loading;
        self._docs_task = Some(spawn_api(
            cx,
            move |c| api::employee_documents(c, id),
            |this, r, _| this.docs = r.into(),
        ));
    }

    fn personal(&self, e: &Employee, cx: &App) -> AnyElement {
        v_flex()
            .when(!e.display_name.is_empty(), |d| {
                d.child(info_row(t("hrCommon.name"), e.display_name.clone(), cx))
            })
            .when(!e.email.is_empty(), |d| {
                d.child(info_row(t("hrEmployees.form.email"), e.email.clone(), cx))
            })
            .child(info_row(
                t("hrEmployees.form.userId"),
                e.user_id.to_string(),
                cx,
            ))
            .when(!e.job_title.is_empty(), |d| {
                d.child(info_row(
                    t("hrEmployees.form.jobTitle"),
                    e.job_title.clone(),
                    cx,
                ))
            })
            .child(info_row(
                t("hrEmployees.form.currency"),
                ui::or_dash(&e.currency),
                cx,
            ))
            .into_any_element()
    }

    fn employment(&self, e: &Employee, cx: &App) -> AnyElement {
        let mode = json_str(e, "account_creation_mode");
        v_flex()
            .child(info_row(
                t("hrEmployees.contractType"),
                contract_label(&e.contract_type),
                cx,
            ))
            .child(info_row(
                t("hrEmployees.hireDate"),
                date_or_dash(&e.hire_date),
                cx,
            ))
            .child(info_row(
                t("hrEmployees.form.probationEndDate"),
                date_or_dash(&e.probation_end_date),
                cx,
            ))
            .when(can_view_compensation(cx), |d| {
                d.child(info_row(
                    t("hrEmployees.salary"),
                    pay_label(e.monthly_salary, e.hourly_rate, &e.currency),
                    cx,
                ))
            })
            .child(info_row(
                t("hrEmployees.form.accountCreationMode"),
                account_mode_label(&mode),
                cx,
            ))
            .into_any_element()
    }

    fn documents(&self, cx: &mut Context<Self>) -> AnyElement {
        let retry = cx.listener(|this, _, _, cx| this.load_docs(cx));
        let today = format::today();
        widgets::loadable(
            &self.docs,
            retry,
            |docs| {
                let upload = Button::new("go-docs")
                    .outline()
                    .small()
                    .label(t("hrStaff.profile.goToDocuments"))
                    .on_click(|_, _, cx| navigate("/hr/documents", cx));
                if docs.is_empty() {
                    return widgets::empty_state(
                        IconName::FileText,
                        t("hrDocuments.vault.emptyTitle"),
                        Some(t("hrDocuments.vault.emptyDescription").into()),
                        Some(upload.into_any_element()),
                        cx,
                    )
                    .into_any_element();
                }
                let expiring = docs
                    .iter()
                    .filter(|d| expiring_or_expired(&d.expiry_date, today))
                    .count();
                v_flex()
                    .gap_3()
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_between()
                            .child(widgets::section_title(t("hrDocuments.vault.title"), cx))
                            .child(upload),
                    )
                    .when(expiring > 0, |d| {
                        d.child(widgets::inline_error(
                            t_count("hrDocuments.vault.expiryWarning", expiring as i64, &[]),
                            cx,
                        ))
                    })
                    .child(doc_row(
                        t("hrDocuments.vault.table.name"),
                        t("hrDocuments.vault.table.type"),
                        t("hrDocuments.vault.table.storageMode"),
                        t("hrDocuments.vault.table.expiryDate").into_any_element(),
                        true,
                        cx,
                    ))
                    .children(docs.iter().map(|d| {
                        let expiry = if d.expiry_date.is_empty() {
                            div().child("—").into_any_element()
                        } else if is_expired(&d.expiry_date, today) {
                            widgets::status_tag(format::date(&d.expiry_date), Tone::Danger)
                                .into_any_element()
                        } else if expiring_or_expired(&d.expiry_date, today) {
                            widgets::status_tag(format::date(&d.expiry_date), Tone::Warning)
                                .into_any_element()
                        } else {
                            div().child(format::date(&d.expiry_date)).into_any_element()
                        };
                        doc_row(
                            ui::or_dash(&d.name),
                            ui::status_label("hrDocuments.vault.types", &d.document_type),
                            ui::status_label("hrDocuments.vault.storageModes", &d.storage_mode),
                            expiry,
                            false,
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        )
    }
}

fn doc_row(
    name: String,
    kind: String,
    mode: String,
    expiry: AnyElement,
    header: bool,
    cx: &App,
) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .gap_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_sm()
        .when(header, |d| {
            d.text_color(cx.theme().muted_foreground).font_medium()
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_start(cx)
                .child(name),
        )
        .child(div().w(px(140.)).text_start(cx).child(kind))
        .child(div().w(px(110.)).text_start(cx).child(mode))
        .child(div().w(px(140.)).child(expiry))
        .into_any_element()
}

fn json_str(e: &Employee, key: &str) -> String {
    crate::json::str(&e.raw, key)
}

fn date_or_dash(raw: &str) -> String {
    if raw.is_empty() {
        "—".into()
    } else {
        format::date(raw)
    }
}

fn account_mode_label(mode: &str) -> String {
    match mode {
        "hr_created" => t("hrEmployees.form.hrCreated"),
        "invite_link" => t("hrEmployees.form.inviteLink"),
        other => ui::or_dash(other),
    }
}

impl Render for EmployeeDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let back = ui::back_button("/hr/employees");
        let Some(e) = self.data.ready().cloned() else {
            let body = match &self.data {
                Loadable::Failed(ApiError::NotFound(_)) => widgets::empty_state(
                    IconName::UserX,
                    t("hrErrors.notFound"),
                    None,
                    Some(
                        Button::new("back-list")
                            .outline()
                            .small()
                            .label(t("hrCommon.back"))
                            .on_click(|_, _, cx| navigate("/hr/employees", cx))
                            .into_any_element(),
                    ),
                    cx,
                )
                .into_any_element(),
                other => {
                    let retry = cx.listener(|this, _, _, cx| this.load(cx));
                    widgets::loadable(other, retry, |_| div().into_any_element(), cx)
                }
            };
            return widgets::page(
                "hr-employee",
                v_flex()
                    .items_start()
                    .child(back)
                    .child(widgets::page_header(
                        t("hrCommon.pageTitles.employeeDetail"),
                        None,
                        vec![],
                        cx,
                    )),
                body,
            );
        };
        let tabs = ui::tabs(
            "employee-tab",
            vec![
                t("hrEmployees.personalInfo").into(),
                t("hrEmployees.employmentInfo").into(),
                t("hrEmployees.documentsTab").into(),
            ],
            self.tab,
            cx,
            |this, ix, _, cx| {
                this.tab = ix;
                if ix == 2 && matches!(this.docs, Loadable::Idle) {
                    this.load_docs(cx);
                }
                cx.notify();
            },
        );
        let content = match self.tab {
            0 => self.personal(&e, cx),
            1 => self.employment(&e, cx),
            _ => self.documents(cx),
        };
        let header = h_flex()
            .flex_row_dir(cx)
            .gap_3()
            .items_center()
            .child(
                div()
                    .text_xl()
                    .font_semibold()
                    .text_start(cx)
                    .child(e.label()),
            )
            .child(widgets::status_tag(
                status_label(&e.status),
                ui::status_tone(&e.status),
            ));
        widgets::page(
            "hr-employee",
            v_flex().items_start().gap_2().child(back).child(header),
            v_flex()
                .gap_4()
                .child(tabs)
                .child(widgets::card(cx).child(content)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{expiring_or_expired, is_expired};
    use jiff::civil::date;

    #[test]
    fn documents_expire_after_their_last_day() {
        let today = date(2026, 12, 10);
        assert!(!is_expired("2026-12-10", today));
        assert!(is_expired("2026-12-09", today));
        assert!(expiring_or_expired("2026-12-24", today));
        assert!(!expiring_or_expired("2026-12-25", today));
        assert!(!expiring_or_expired("", today));
    }
}
