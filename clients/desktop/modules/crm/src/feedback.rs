//! Feedback and NPS (port of `features/feedback/Feedback.tsx`).

use contracts::crm::feedback::v1::{Feedback, FeedbackServiceClient, ListFeedbackQuery};
use gpui_kit::component::{button::Button, Icon};
use rtylr_ui::prelude::*;

/// Every page of feedback; a short page before `total` is an error, not the end.
fn fetch_all(c: &rtylr_api::Client) -> Result<Vec<Feedback>, ApiError> {
    let mut all = Vec::new();
    let mut page = 1;
    loop {
        let q = ListFeedbackQuery {
            page: Some(page),
            page_size: Some(100),
            ..Default::default()
        };
        let res = FeedbackServiceClient(c).list_feedback(&q)?;
        let n = res.feedback.len();
        all.extend(res.feedback);
        let total = res.total.max(0) as usize;
        if n == 0 {
            if all.len() < total {
                return Err(ApiError::Decode("feedback pagination ended early".into()));
            }
            break;
        }
        if all.len() >= total {
            break;
        }
        page += 1;
    }
    Ok(all)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub nps: i64,
    pub avg_rating: f64,
    pub promoters: usize,
    pub detractors: usize,
    pub nps_responses: usize,
}

/// NPS = % promoters (9–10) minus % detractors (0–6); reviews are 1–5 stars.
pub fn summarize(items: &[Feedback]) -> Summary {
    let nps: Vec<_> = items.iter().filter(|f| f.r#type == "nps").collect();
    let reviews: Vec<_> = items.iter().filter(|f| f.r#type == "review").collect();
    let promoters = nps.iter().filter(|f| f.score >= 9).count();
    let detractors = nps.iter().filter(|f| f.score < 7).count();
    let denom = nps.len().max(1) as f64;
    let avg_rating = if reviews.is_empty() {
        0.0
    } else {
        reviews.iter().map(|f| f.score as f64).sum::<f64>() / reviews.len() as f64
    };
    Summary {
        nps: (((promoters as f64 - detractors as f64) / denom) * 100.0).round() as i64,
        avg_rating,
        promoters,
        detractors,
        nps_responses: nps.len(),
    }
}

pub struct FeedbackPage {
    data: Loadable<Vec<Feedback>>,
    _task: Option<Task<()>>,
}

impl FeedbackPage {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            data: Loadable::Loading,
            _task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(cx, fetch_all, |this, r, _| this.data = r.into()));
    }
}

fn green() -> Hsla {
    rgb(0x10b981).into()
}
fn amber() -> Hsla {
    rgb(0xf59e0b).into()
}
fn red() -> Hsla {
    rgb(0xef4444).into()
}

fn row(f: &Feedback, cx: &App) -> impl IntoElement {
    let score = if f.r#type == "review" {
        h_flex()
            .gap_0p5()
            .children((0..5).map(|i| {
                Icon::new(IconName::Star)
                    .size_3()
                    .text_color(if i < f.score {
                        amber()
                    } else {
                        cx.theme().muted_foreground
                    })
            }))
            .into_any_element()
    } else {
        let color = if f.score >= 9 {
            green()
        } else if f.score >= 7 {
            amber()
        } else {
            red()
        };
        div()
            .px_2()
            .rounded_full()
            .text_xs()
            .font_semibold()
            .bg(color.opacity(0.12))
            .text_color(color)
            .child(format!("NPS {}", f.score))
            .into_any_element()
    };
    v_flex()
        .gap_1()
        .py_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .child(f.customer_name.clone()),
                )
                .child(score)
                .child(div().flex_1())
                .child(widgets::muted(format::date_time(&f.created_at), cx)),
        )
        .when(!f.comment.is_empty(), |d| {
            d.child(div().text_sm().text_start(cx).child(f.comment.clone()))
        })
        .when(!f.source.is_empty(), |d| {
            d.child(widgets::muted(
                t_args("desktopCrm.retention.via", &[("source", &f.source)]),
                cx,
            ))
        })
}

impl Render for FeedbackPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle: SharedString = match &self.data {
            Loadable::Ready(items) => {
                t_count("desktopCrm.retention.responses", items.len() as i64, &[]).into()
            }
            Loadable::Failed(_) => t("crmErrors.refreshAndTryAgain").into(),
            _ => t("crmCommon.loading").into(),
        };
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let body = widgets::loadable(
            &self.data,
            retry,
            |items| {
                let s = summarize(items);
                let denom = s.nps_responses.max(1) as f64;
                let share = |n: usize| ((n as f64 / denom) * 100.0).round().to_string();
                let nps_color = if s.nps >= 50 {
                    green()
                } else if s.nps >= 0 {
                    amber()
                } else {
                    red()
                };
                let tiles = widgets::tile_row(
                    vec![
                        widgets::stat_tile(t("crm.feedback.npsScore"), s.nps.to_string(), None, cx)
                            .text_color(nps_color),
                        widgets::stat_tile(
                            t("crm.feedback.avgRating"),
                            format::number(s.avg_rating, 1),
                            None,
                            cx,
                        ),
                        widgets::stat_tile(
                            t("crm.feedback.promoters"),
                            s.promoters.to_string(),
                            Some(
                                t_args(
                                    "desktopCrm.retention.ofNps",
                                    &[("percent", &share(s.promoters))],
                                )
                                .into(),
                            ),
                            cx,
                        ),
                        widgets::stat_tile(
                            t("crm.feedback.detractors"),
                            s.detractors.to_string(),
                            Some(
                                t_args(
                                    "desktopCrm.retention.ofNps",
                                    &[("percent", &share(s.detractors))],
                                )
                                .into(),
                            ),
                            cx,
                        ),
                    ],
                    cx,
                );
                let list = if items.is_empty() {
                    widgets::empty_state(
                        IconName::MessageSquare,
                        t("crm.feedback.empty"),
                        Some(t("crm.feedback.emptyDescription").into()),
                        None,
                        cx,
                    )
                    .into_any_element()
                } else {
                    v_flex()
                        .children(items.iter().map(|f| row(f, cx)))
                        .into_any_element()
                };
                v_flex()
                    .gap_5()
                    .child(tiles)
                    .child(
                        widgets::card(cx)
                            .child(widgets::section_title(t("crm.feedback.recentReviews"), cx))
                            .child(list),
                    )
                    .into_any_element()
            },
            cx,
        );
        widgets::page(
            "crm-feedback",
            widgets::page_header(
                t("crm.feedback.title"),
                Some(subtitle),
                vec![Button::new("refresh")
                    .outline()
                    .small()
                    .label(t("crm.actions.refresh"))
                    .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                    .into_any_element()],
                cx,
            ),
            body,
        )
    }
}

pub fn page(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    cx.new(FeedbackPage::new).into()
}

#[cfg(test)]
mod tests {
    use super::summarize;
    use rtylr_api::contracts::crm::feedback::v1::Feedback;

    fn fb(kind: &str, score: i32) -> Feedback {
        Feedback {
            r#type: kind.into(),
            score,
            ..Default::default()
        }
    }

    #[test]
    fn nps_counts_promoters_minus_detractors() {
        let items = [
            fb("nps", 10),
            fb("nps", 9),
            fb("nps", 8),
            fb("nps", 3),
            fb("review", 4),
            fb("review", 5),
        ];
        let s = summarize(&items);
        assert_eq!((s.promoters, s.detractors, s.nps_responses), (2, 1, 4));
        assert_eq!(s.nps, 25);
        assert_eq!(s.avg_rating, 4.5);
        assert_eq!(summarize(&[]).nps, 0);
    }
}
