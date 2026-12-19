use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use onion_hr_time_off::application::TimeOffNotifier;
use onion_hr_time_off::domain::{
    TimeOffNotice, TIME_OFF_APPROVED, TIME_OFF_REJECTED, TIME_OFF_REQUESTED,
};
use onion_notifications::application::Inbox;
use onion_notifications::domain::{Event, Resolution};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;

use super::IdentityService;

const TIME_OFF_APP: &str = "hr";
const TIME_OFF_SUBJECT: &str = "hr_time_off_request";
const TIME_OFF_LINK: &str = "/hr/time-off";
const APPROVE_PERMISSION: &str = "hr:time_off:approve";

pub struct TimeOffNotices {
    pub inbox: Inbox,
    pub identity: Arc<IdentityService>,
}

impl TimeOffNotices {
    async fn keep_with_permission(
        &self,
        business: i64,
        permission: &str,
        user_ids: &[i64],
    ) -> Vec<i64> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for &user_id in user_ids {
            if user_id <= 0 || !seen.insert(user_id) {
                continue;
            }
            let Ok(access) = self.identity.effective_access(business, user_id).await else {
                continue;
            };
            let user = AuthUser {
                user_id,
                business_id: business,
                effective_access: Some(access),
                ..Default::default()
            };
            let allowed = if permission.is_empty() {
                user.has_app_access(APP_HR)
            } else {
                user.has_app_permission(APP_HR, permission)
            };
            if allowed {
                out.push(user_id);
            }
        }
        out
    }
}

#[async_trait]
impl TimeOffNotifier for TimeOffNotices {
    async fn notify(&self, notice: &TimeOffNotice) -> Result<(), String> {
        let title = match notice.event.as_str() {
            TIME_OFF_REQUESTED => "Time off to approve",
            TIME_OFF_APPROVED => "Time off approved",
            TIME_OFF_REJECTED => "Time off declined",
            _ => return Ok(()),
        };
        if notice.request_id <= 0 {
            return Ok(());
        }
        let recipients = self
            .keep_with_permission(notice.business_id, "", &notice.recipients)
            .await;
        if recipients.is_empty() {
            return Ok(());
        }
        let subject = if notice.request_type.trim().is_empty() {
            "Time off".to_string()
        } else {
            notice.request_type.trim().to_string()
        };
        let mut body = format!("{}/{}", notice.start_date, notice.end_date);
        let reason = notice.reason.trim();
        if !reason.is_empty() {
            body.push('\n');
            body.push_str(reason);
        }
        self.inbox
            .notify(
                &Event {
                    business: notice.business_id,
                    app: TIME_OFF_APP.to_string(),
                    event: format!("hr.leave.{}", notice.event),
                    actor: notice.actor_id,
                    subject_type: TIME_OFF_SUBJECT.to_string(),
                    subject_id: notice.request_id,
                    subject_title: subject,
                    title: title.to_string(),
                    body,
                    link: TIME_OFF_LINK.to_string(),
                    needs_action: notice.needs_action,
                    ..Default::default()
                },
                recipients,
            )
            .await?;
        Ok(())
    }

    async fn resolve(&self, business_id: i64, request_id: i64) -> Result<(), String> {
        self.inbox
            .resolve(Resolution {
                business: business_id,
                app: TIME_OFF_APP,
                subject_type: TIME_OFF_SUBJECT,
                id: request_id,
                user: None,
                event: None,
            })
            .await
    }

    async fn approvers(&self, business_id: i64) -> Result<Vec<i64>, String> {
        let audience = self
            .inbox
            .audience(business_id)
            .await
            .map_err(|error| error.to_string())?;
        Ok(self
            .keep_with_permission(business_id, APPROVE_PERMISSION, &audience)
            .await)
    }
}
