use crate::{
    application::{InboxStore, ProfileStore, UnsubscribeLinks},
    domain::{BulkAction, Change, InboxError, ProfileError, Recipient},
};
use chrono::{DateTime, Utc};
use sqlx::MySqlPool;
use voxie_contracts::contracts::hub::notification::v1::types::{
    ListMutesResponse, Mute, NotificationLevel, RemoveMuteRequest, SnoozedNotification,
};

pub struct SqlxInbox(pub MySqlPool);
mod page;
const NOTICE_SELECT:&str="SELECT n.*,CAST(n.created_at AS DATETIME(6)) creation_time,CAST(n.resolved_at IS NOT NULL AS SIGNED) handled,
        (SELECT COALESCE(NULLIF(u.full_name,''),u.email) FROM users u JOIN businesses b ON b.id=n.business_id
         WHERE u.id=n.actor_id AND (b.owner_id=u.id OR u.business_id=b.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id))) display_name";
mod email;
mod push;
use crate::application::Route;
use crate::domain::preferences::{defaults, resolve, Choices};
use std::collections::{HashMap, HashSet};
use voxie_contracts::contracts::hub::notification::v1::types::{
    DeliverySettings, PreferenceChoice,
};
#[cfg(test)]
mod tests;

fn push_users(query: &mut sqlx::QueryBuilder<sqlx::MySql>, users: &[i64]) {
    query.push(" AND user_id IN (");
    let mut ids = query.separated(",");
    for user in users {
        ids.push_bind(*user);
    }
    query.push(")");
}

/// The business owner, and which of the given users are the owner or active
/// members. `None` when the business does not meet the `active` condition.
async fn members(
    executor: impl sqlx::MySqlExecutor<'_>,
    business: i64,
    users: &[i64],
    active: &str,
) -> sqlx::Result<Option<(i64, HashSet<i64>)>> {
    let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "SELECT b.owner_id,m.user_id FROM businesses b LEFT JOIN authorization_business_members m ON m.business_id=b.id AND m.status='active'",
    );
    push_users(&mut query, users);
    query
        .push(" WHERE b.id=")
        .push_bind(business)
        .push(" AND ")
        .push(active);
    let rows: Vec<(i64, Option<i64>)> = query.build_query_as().fetch_all(executor).await?;
    Ok(rows.first().map(|(owner, _)| {
        let mut known: HashSet<i64> = rows.iter().filter_map(|(_, user)| *user).collect();
        known.insert(*owner);
        (*owner, known)
    }))
}

impl SqlxInbox {
    /// Resolves notifications by id and returns who they belong to. Updating them through the
    /// filter that found them would lock rows in an order that differs between requests.
    async fn resolve_found(&self, open: Vec<(i64, i64)>) -> sqlx::Result<Vec<i64>> {
        if open.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("UPDATE hub_notifications SET resolved_at=CURRENT_TIMESTAMP,is_read=TRUE WHERE needs_action=TRUE AND resolved_at IS NULL AND id IN (");
        let mut ids = query.separated(",");
        for (id, _) in &open {
            ids.push_bind(id);
        }
        query.push(")");
        query.build().execute(&self.0).await?;
        let mut users: Vec<i64> = open.into_iter().map(|(_, user)| user).collect();
        users.sort_unstable();
        users.dedup();
        Ok(users)
    }
    async fn delivery_settings(
        &self,
        business: i64,
        users: &[i64],
    ) -> sqlx::Result<HashMap<i64, DeliverySettings>> {
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("SELECT user_id,CAST(email_mode AS CHAR),CAST(digest_time AS CHAR),CAST(timezone AS CHAR),quiet_enabled,CAST(quiet_start AS CHAR),CAST(quiet_end AS CHAR),CAST(quiet_days AS SIGNED),
            CAST(IF(paused_until>UTC_TIMESTAMP(),DATE_FORMAT(paused_until,'%Y-%m-%dT%H:%i:%sZ'),NULL) AS CHAR) FROM hub_notification_settings WHERE business_id=");
        query.push_bind(business);
        push_users(&mut query, users);
        Ok(query
            .build_query_as::<(
                i64,
                String,
                String,
                String,
                bool,
                String,
                String,
                i64,
                Option<String>,
            )>()
            .fetch_all(&self.0)
            .await?
            .into_iter()
            .map(
                |(
                    user,
                    email_mode,
                    digest_time,
                    timezone,
                    quiet_enabled,
                    quiet_start,
                    quiet_end,
                    days,
                    paused_until,
                )| {
                    (
                        user,
                        DeliverySettings {
                            email_mode,
                            digest_time,
                            timezone,
                            quiet_enabled,
                            quiet_start,
                            quiet_end,
                            quiet_days: days as i32,
                            paused_until,
                        },
                    )
                },
            )
            .collect())
    }
    async fn insert_events<'a>(
        executor: impl sqlx::MySqlExecutor<'_>,
        rows: impl IntoIterator<Item = (&'a crate::domain::Event, &'a Route)>,
    ) -> sqlx::Result<sqlx::mysql::MySqlQueryResult> {
        use crate::domain::schedule::hold_until;
        let now = Utc::now();
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("INSERT INTO hub_notifications(owner_id,business_id,user_id,app,event_type,title,body,type,actor_id,subject_type,subject_id,subject_title,context_label,context_color,dedupe_key,link,needs_action,show_in_app,email_wanted,email_due_at,push_wanted,push_due_at,breakthrough) ");
        query.push_values(rows, |mut row, (e, route)| {
            let &Route {
                user,
                owner,
                visible,
                email,
                push,
                breakthrough: through,
                ref settings,
            } = route;
            let due = |minutes| {
                let at = now + chrono::TimeDelta::minutes(minutes);
                (if through {
                    at
                } else {
                    hold_until(settings, at)
                })
                .naive_utc()
            };
            let email_due = (email && settings.email_mode != "digest").then(|| due(5));
            let push_due = push.then(|| due(1));
            let kind = match e.event.as_str() {
                "flow.task.status_changed" | "flow.task.unblocked" => "status_change",
                "flow.task.mentioned" => "mention",
                "flow.task.commented" => "comment",
                "flow.task.keyword" => "keyword",
                _ => "info",
            };
            row.push_bind(owner)
                .push_bind(e.business)
                .push_bind(user)
                .push_bind(&e.app)
                .push_bind(&e.event)
                .push_bind(&e.title)
                .push("NULLIF(")
                .push_bind_unseparated(&e.body)
                .push_unseparated(",'')")
                .push_bind(kind)
                .push_bind((e.actor > 0).then_some(e.actor))
                .push_bind(&e.subject_type)
                .push_bind((e.subject_id > 0).then_some(e.subject_id))
                .push_bind(&e.subject_title)
                .push_bind(&e.context)
                .push_bind(&e.color)
                .push("NULLIF(")
                .push_bind_unseparated(&e.dedupe)
                .push_unseparated(",'')")
                .push("NULLIF(")
                .push_bind_unseparated(&e.link)
                .push_unseparated(",'')")
                .push_bind(e.needs_action)
                .push_bind(visible)
                .push_bind(email)
                .push_bind(email_due)
                .push_bind(push)
                .push_bind(push_due)
                .push_bind(through);
        });
        query.push(" ON DUPLICATE KEY UPDATE id=id");
        query.build().execute(executor).await
    }
    async fn own_delivery_settings(&self, r: Recipient) -> sqlx::Result<DeliverySettings> {
        Ok(self
            .delivery_settings(r.business, &[r.user])
            .await?
            .remove(&r.user)
            .unwrap_or_else(defaults))
    }
    async fn bulk(
        &self,
        recipient: Recipient,
        action: BulkAction,
        ids: Vec<i64>,
    ) -> Result<u64, InboxError> {
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("UPDATE hub_notifications SET ");
        // SQLx enables CLIENT_FOUND_ROWS. Match only rows whose stored value will change.
        let guard = match action {
            BulkAction::Read => {
                query.push("is_read=TRUE");
                "is_read=FALSE"
            }
            BulkAction::Unread => {
                query.push("is_read=FALSE");
                "is_read=TRUE"
            }
            BulkAction::Done => {
                query.push("resolved_at=CASE WHEN needs_action=TRUE THEN COALESCE(resolved_at,CURRENT_TIMESTAMP) ELSE resolved_at END, is_read=TRUE");
                "(is_read=FALSE OR (needs_action=TRUE AND resolved_at IS NULL))"
            }
            BulkAction::Snooze(end) => {
                query
                    .push("snoozed_until=")
                    .push_bind(end.naive_utc())
                    .push(", is_read=FALSE");
                "(is_read=TRUE OR NOT (snoozed_until <=> CAST("
            }
        };
        query
            .push(" WHERE business_id=")
            .push_bind(recipient.business)
            .push(" AND user_id=")
            .push_bind(recipient.user)
            .push(" AND ")
            .push(guard);
        if let BulkAction::Snooze(end) = action {
            query.push_bind(end.naive_utc()).push(" AS DATETIME(0))))");
        }
        query.push(" AND id IN (");
        let mut values = query.separated(",");
        for id in ids {
            values.push_bind(id);
        }
        query.push(")");
        Ok(query.build().execute(&self.0).await?.rows_affected())
    }
}

impl From<sqlx::Error> for InboxError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}

#[async_trait::async_trait]
impl InboxStore for SqlxInbox {
    async fn resolve(&self, res: &crate::domain::Resolution<'_>) -> sqlx::Result<Vec<i64>> {
        let open = sqlx::query_as::<_, (i64, i64)>("SELECT id,user_id FROM hub_notifications WHERE business_id=? AND app=? AND subject_type=? AND subject_id=? AND needs_action=TRUE AND resolved_at IS NULL AND (? IS NULL OR user_id=?) AND (? IS NULL OR event_type=?)")
            .bind(res.business).bind(res.app).bind(res.subject_type).bind(res.id).bind(res.user).bind(res.user).bind(res.event).bind(res.event).fetch_all(&self.0).await?;
        self.resolve_found(open).await
    }
    async fn resolve_many(&self, res: &crate::domain::Resolutions<'_>) -> sqlx::Result<Vec<i64>> {
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
            "SELECT id,subject_id,user_id,CAST(event_type AS CHAR) FROM hub_notifications WHERE needs_action=TRUE AND resolved_at IS NULL AND business_id=",
        );
        query
            .push_bind(res.business)
            .push(" AND app=")
            .push_bind(res.app)
            .push(" AND subject_type=")
            .push_bind(res.subject_type)
            .push(" AND subject_id IN (");
        let mut subjects = query.separated(",");
        for (id, _) in res.subjects {
            subjects.push_bind(id);
        }
        query.push(")");
        let wanted: std::collections::HashSet<(i64, Option<i64>)> =
            res.subjects.iter().copied().collect();
        let open: Vec<(i64, i64)> = query
            .build_query_as::<(i64, i64, i64, Option<String>)>()
            .fetch_all(&self.0)
            .await?
            .into_iter()
            .filter(|(_, subject, user, event)| {
                wanted.contains(&(*subject, None))
                    || (wanted.contains(&(*subject, Some(*user)))
                        && event.as_deref() == Some(res.event))
            })
            .map(|(id, _, user, _)| (id, user))
            .collect();
        self.resolve_found(open).await
    }
    async fn routes(
        &self,
        e: &crate::domain::Event,
        users: &[i64],
        push: bool,
    ) -> sqlx::Result<Vec<Route>> {
        if users.is_empty() {
            return Ok(Vec::new());
        }
        let Some((owner, known)) = members(&self.0, e.business, users, "b.is_active=TRUE").await?
        else {
            return Ok(Vec::new());
        };
        let mut users: Vec<i64> = users
            .iter()
            .copied()
            .filter(|u| known.contains(u))
            .collect();
        if !users.is_empty() && e.subject_id > 0 && !e.subject_type.is_empty() {
            let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
                "SELECT user_id FROM hub_notification_mutes WHERE business_id=",
            );
            query
                .push_bind(e.business)
                .push(" AND app=")
                .push_bind(&e.app)
                .push(" AND subject_type=")
                .push_bind(&e.subject_type)
                .push(" AND subject_id=")
                .push_bind(e.subject_id);
            push_users(&mut query, &users);
            let muted: Vec<i64> = query.build_query_scalar().fetch_all(&self.0).await?;
            users.retain(|user| !muted.contains(user));
        }
        if users.is_empty() {
            return Ok(Vec::new());
        }

        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
            "SELECT user_id,CAST(event_type AS CHAR),CAST(channel AS CHAR),enabled FROM hub_notification_preferences WHERE business_id=",
        );
        query
            .push_bind(e.business)
            .push(" AND event_type=")
            .push_bind(&e.event);
        push_users(&mut query, &users);
        let mut personal: HashMap<i64, Choices> = HashMap::new();
        for (user, event, channel, enabled) in query
            .build_query_as::<(i64, String, String, bool)>()
            .fetch_all(&self.0)
            .await?
        {
            personal
                .entry(user)
                .or_default()
                .push((event, channel, enabled));
        }
        let workspace: Choices = sqlx::query_as(
            "SELECT CAST(event_type AS CHAR),CAST(channel AS CHAR),enabled FROM hub_notification_defaults WHERE business_id=? AND event_type=?",
        )
        .bind(e.business)
        .bind(&e.event)
        .fetch_all(&self.0)
        .await?;
        let mut settings = self.delivery_settings(e.business, &users).await?;
        let direct =
            e.actor > 0 && matches!(e.event.rsplit('.').next(), Some("assigned" | "mentioned"));
        let breakthrough: Vec<i64> = if direct {
            let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
                "SELECT user_id FROM hub_notification_important_people WHERE business_id=",
            );
            query
                .push_bind(e.business)
                .push(" AND person_id=")
                .push_bind(e.actor);
            push_users(&mut query, &users);
            query.build_query_scalar().fetch_all(&self.0).await?
        } else {
            Vec::new()
        };

        Ok(users
            .into_iter()
            .filter_map(|user| {
                let (resolved, _) = resolve(
                    personal.remove(&user).unwrap_or_default(),
                    workspace.clone(),
                );
                let enabled = |channel: &str| {
                    resolved
                        .iter()
                        .find(|p| p.event_type == e.event && p.channel == channel)
                        .map_or(channel == "in_app", |p| p.enabled)
                };
                let (visible, email, push) =
                    (enabled("in_app"), enabled("email"), push && enabled("push"));
                (visible || email || push).then(|| Route {
                    user,
                    owner,
                    visible,
                    email,
                    push,
                    breakthrough: (email || push) && breakthrough.contains(&user),
                    settings: settings.remove(&user).unwrap_or_else(defaults),
                })
            })
            .collect())
    }
    async fn create_event(&self, e: &crate::domain::Event, route: &Route) -> sqlx::Result<bool> {
        let inserted = Self::insert_events(&self.0, [(e, route)]).await?;
        Ok(route.visible && inserted.last_insert_id() > 0)
    }
    async fn create_for_all(&self, e: &crate::domain::Event, routes: &[Route]) -> sqlx::Result<()> {
        // Keeps each statement well under MySQL's limit of 65,535 values.
        let mut tx = self.0.begin().await?;
        for routes in routes.chunks(500) {
            Self::insert_events(&mut *tx, routes.iter().map(|route| (e, route))).await?;
        }
        tx.commit().await
    }
    async fn muted_subjects(
        &self,
        user: i64,
        e: &crate::domain::Event,
        subjects: &[i64],
    ) -> sqlx::Result<Vec<i64>> {
        if subjects.is_empty() || e.subject_type.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(
            "SELECT subject_id FROM hub_notification_mutes WHERE business_id=",
        );
        query
            .push_bind(e.business)
            .push(" AND user_id=")
            .push_bind(user)
            .push(" AND app=")
            .push_bind(&e.app)
            .push(" AND subject_type=")
            .push_bind(&e.subject_type)
            .push(" AND subject_id IN (");
        let mut ids = query.separated(",");
        for id in subjects {
            ids.push_bind(id);
        }
        query.push(")");
        query.build_query_scalar().fetch_all(&self.0).await
    }
    async fn create_events(
        &self,
        events: &[&crate::domain::Event],
        route: &Route,
    ) -> sqlx::Result<()> {
        Self::insert_events(&self.0, events.iter().map(|event| (*event, route)))
            .await
            .map(|_| ())
    }
    async fn link(
        &self,
        token: &str,
        after: chrono::NaiveDateTime,
    ) -> sqlx::Result<Option<(Recipient, String, String)>> {
        Ok(sqlx::query_as::<_,(i64,i64,String,String)>("SELECT t.business_id,t.user_id,CAST(t.event_type AS CHAR),CAST(COALESCE(p.language,'en') AS CHAR)
            FROM hub_notification_unsubscribe_tokens t LEFT JOIN hub_notification_profiles p ON p.user_id=t.user_id WHERE t.token_hash=? AND t.created_at>? LIMIT 1")
            .bind(secret_hash(token)).bind(after).fetch_optional(&self.0).await?.map(|(business,user,event,lang)|(Recipient{business,user},event,lang)))
    }
    async fn settings(&self, r: Recipient) -> sqlx::Result<(Choices, Choices, DeliverySettings)> {
        let own=sqlx::query_as("SELECT CAST(event_type AS CHAR),CAST(channel AS CHAR),enabled FROM hub_notification_preferences WHERE business_id=? AND user_id=?").bind(r.business).bind(r.user).fetch_all(&self.0).await?;
        let workspace = sqlx::query_as(
            "SELECT CAST(event_type AS CHAR),CAST(channel AS CHAR),enabled FROM hub_notification_defaults WHERE business_id=?",
        )
        .bind(r.business)
        .fetch_all(&self.0)
        .await?;
        Ok((own, workspace, self.own_delivery_settings(r).await?))
    }
    async fn save_settings(
        &self,
        r: Recipient,
        workspace: bool,
        choices: Vec<PreferenceChoice>,
        delivery: Option<DeliverySettings>,
    ) -> sqlx::Result<()> {
        if !choices.is_empty() {
            let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new(if workspace {
                "INSERT INTO hub_notification_defaults(business_id,updated_by,event_type,channel,enabled) "
            } else {
                "INSERT INTO hub_notification_preferences(business_id,user_id,event_type,channel,enabled) "
            });
            query.push_values(choices, |mut row, c| {
                row.push_bind(r.business)
                    .push_bind(r.user)
                    .push_bind(c.event_type)
                    .push_bind(c.channel)
                    .push_bind(c.enabled);
            });
            query.push(" ON DUPLICATE KEY UPDATE enabled=VALUES(enabled)");
            if workspace {
                query.push(",updated_by=VALUES(updated_by)");
            }
            query.build().execute(&self.0).await?;
        }
        if let Some(d) = delivery {
            sqlx::query("INSERT INTO hub_notification_settings(business_id,user_id,email_mode,digest_time,timezone,quiet_enabled,quiet_start,quiet_end,quiet_days)
                VALUES(?,?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE email_mode=VALUES(email_mode),digest_time=VALUES(digest_time),timezone=VALUES(timezone),
                quiet_enabled=VALUES(quiet_enabled),quiet_start=VALUES(quiet_start),quiet_end=VALUES(quiet_end),quiet_days=VALUES(quiet_days)")
                .bind(r.business).bind(r.user).bind(d.email_mode).bind(d.digest_time).bind(d.timezone).bind(d.quiet_enabled).bind(d.quiet_start).bind(d.quiet_end).bind(d.quiet_days).execute(&self.0).await?;
        }
        Ok(())
    }
    async fn reset(&self, r: Recipient) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM hub_notification_preferences WHERE business_id=? AND user_id=?")
            .bind(r.business)
            .bind(r.user)
            .execute(&self.0)
            .await?;
        Ok(())
    }
    async fn list(
        &self,
        r: Recipient,
        filter: crate::domain::Filter,
        cursor: Option<(chrono::NaiveDateTime, i64)>,
    ) -> sqlx::Result<
        voxie_contracts::contracts::hub::notification::v1::types::ListNotificationsResponse,
    > {
        page::list(&self.0, r, filter, cursor).await
    }
    async fn levels(&self, r: Recipient) -> sqlx::Result<Vec<NotificationLevel>> {
        Ok(sqlx::query_as::<_,(String,String,i64,String)>("SELECT CAST(app AS CHAR),CAST(scope_type AS CHAR),scope_id,CAST(level AS CHAR) FROM hub_notification_levels WHERE business_id=? AND user_id=? ORDER BY app,scope_type,scope_id LIMIT 1000")
            .bind(r.business).bind(r.user).fetch_all(&self.0).await?.into_iter().map(|(app,scope_type,scope_id,level)|NotificationLevel{app,scope_type,scope_id,level}).collect())
    }
    async fn save_level(&self, r: Recipient, l: &NotificationLevel) -> sqlx::Result<bool> {
        if l.level == "default" {
            sqlx::query("DELETE FROM hub_notification_levels WHERE business_id=? AND user_id=? AND app=? AND scope_type=? AND scope_id=?")
                .bind(r.business).bind(r.user).bind(&l.app).bind(&l.scope_type).bind(l.scope_id).execute(&self.0).await?;
            return Ok(true);
        }
        let mut tx = self.0.begin().await?;
        let existing=sqlx::query_scalar::<_,i64>("SELECT CAST(app=? AND scope_type=? AND scope_id=? AS SIGNED) FROM hub_notification_levels WHERE business_id=? AND user_id=? FOR UPDATE")
            .bind(&l.app).bind(&l.scope_type).bind(l.scope_id).bind(r.business).bind(r.user).fetch_all(&mut *tx).await?;
        if existing.len() >= 500 && !existing.contains(&1) {
            return Ok(false);
        }
        sqlx::query("INSERT INTO hub_notification_levels(business_id,user_id,app,scope_type,scope_id,level) VALUES(?,?,?,?,?,?) ON DUPLICATE KEY UPDATE level=VALUES(level)")
            .bind(r.business).bind(r.user).bind(&l.app).bind(&l.scope_type).bind(l.scope_id).bind(&l.level).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(true)
    }
    async fn mutes(&self, r: Recipient) -> sqlx::Result<ListMutesResponse> {
        let mutes=sqlx::query_as::<_,(String,String,i64,String,String,String)>("SELECT CAST(app AS CHAR),CAST(subject_type AS CHAR),subject_id,COALESCE(subject_title,''),COALESCE(context_label,''),DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ') FROM hub_notification_mutes WHERE business_id=? AND user_id=? ORDER BY created_at DESC LIMIT 200")
            .bind(r.business).bind(r.user).fetch_all(&self.0).await?.into_iter().map(|(app,subject_type,subject_id,subject_title,context_label,created_at)|Mute{app,subject_type,subject_id,subject_title,context_label,created_at}).collect();
        let snoozed=sqlx::query_as::<_,(i64,String,String,String,String,String)>("SELECT id,CAST(app AS CHAR),title,COALESCE(subject_title,''),COALESCE(context_label,''),DATE_FORMAT(snoozed_until,'%Y-%m-%dT%H:%i:%sZ') FROM hub_notifications WHERE business_id=? AND user_id=? AND snoozed_until>CURRENT_TIMESTAMP ORDER BY snoozed_until LIMIT 200")
            .bind(r.business).bind(r.user).fetch_all(&self.0).await?.into_iter().map(|(id,app,title,subject_title,context_label,until)|SnoozedNotification{id,app,title,subject_title,context_label,until}).collect();
        Ok(ListMutesResponse { mutes, snoozed })
    }
    async fn mute(&self, r: Recipient, id: i64) -> sqlx::Result<bool> {
        sqlx::query("INSERT IGNORE INTO hub_notification_mutes(business_id,user_id,app,subject_type,subject_id,subject_title,context_label)
            SELECT business_id,user_id,app,subject_type,subject_id,subject_title,context_label FROM hub_notifications
            WHERE id=? AND business_id=? AND user_id=? AND subject_type<>'' AND subject_id IS NOT NULL").bind(id).bind(r.business).bind(r.user).execute(&self.0).await?;
        Ok(sqlx::query("SELECT id FROM hub_notifications WHERE id=? AND business_id=? AND user_id=? AND subject_type<>'' AND subject_id IS NOT NULL")
            .bind(id).bind(r.business).bind(r.user).fetch_optional(&self.0).await?.is_some())
    }
    async fn unmute(&self, r: Recipient, record: RemoveMuteRequest) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM hub_notification_mutes WHERE business_id=? AND user_id=? AND app=? AND subject_type=? AND subject_id=?")
            .bind(r.business).bind(r.user).bind(record.app).bind(record.subject_type).bind(record.subject_id).execute(&self.0).await?;
        Ok(())
    }
    async fn keywords(
        &self,
        r: Recipient,
        replace: Option<Vec<String>>,
    ) -> sqlx::Result<Vec<String>> {
        let Some(values) = replace else {
            return sqlx::query_scalar("SELECT keyword FROM hub_notification_keywords WHERE business_id=? AND user_id=? ORDER BY keyword")
                .bind(r.business).bind(r.user).fetch_all(&self.0).await;
        };
        let mut tx = self.0.begin().await?;
        sqlx::query("DELETE FROM hub_notification_keywords WHERE business_id=? AND user_id=?")
            .bind(r.business)
            .bind(r.user)
            .execute(&mut *tx)
            .await?;
        if !values.is_empty() {
            sqlx::QueryBuilder::<sqlx::MySql>::new(
                "INSERT IGNORE INTO hub_notification_keywords(business_id,user_id,keyword) ",
            )
            .push_values(&values, |mut row, word| {
                row.push_bind(r.business)
                    .push_bind(r.user)
                    .push_bind(word.clone());
            })
            .build()
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(values)
    }
    async fn people(
        &self,
        r: Recipient,
        replace: Option<Vec<i64>>,
    ) -> sqlx::Result<Option<Vec<i64>>> {
        let Some(ids) = replace else {
            return sqlx::query_scalar("SELECT person_id FROM hub_notification_important_people WHERE business_id=? AND user_id=? ORDER BY person_id")
                .bind(r.business).bind(r.user).fetch_all(&self.0).await.map(Some);
        };
        let mut tx = self.0.begin().await?;
        if !ids.is_empty() {
            let known = members(
                &mut *tx,
                r.business,
                &ids,
                "COALESCE(b.is_active,TRUE)=TRUE",
            )
            .await?;
            if !known.is_some_and(|(_, known)| ids.iter().all(|id| known.contains(id))) {
                return Ok(None);
            }
        }
        sqlx::query(
            "DELETE FROM hub_notification_important_people WHERE business_id=? AND user_id=?",
        )
        .bind(r.business)
        .bind(r.user)
        .execute(&mut *tx)
        .await?;
        if !ids.is_empty() {
            sqlx::QueryBuilder::<sqlx::MySql>::new(
                "INSERT IGNORE INTO hub_notification_important_people(business_id,user_id,person_id) ",
            )
            .push_values(&ids, |mut row, id| {
                row.push_bind(r.business).push_bind(r.user).push_bind(*id);
            })
            .build()
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(Some(ids))
    }
    async fn directory(&self, business: i64) -> sqlx::Result<Vec<(i64, String)>> {
        Ok(onion_platform::tenant::active_users(&self.0, business)
            .await?
            .into_iter()
            .map(|(id, name, email)| (id, if name.is_empty() { email } else { name }))
            .collect())
    }
    async fn apply(&self, recipient: Recipient, change: Change) -> Result<u64, InboxError> {
        let Recipient { business, user } = recipient;
        let statement = match change {
            Change::ReadAllForApp(app)=>sqlx::query(
                "UPDATE hub_notifications SET is_read=TRUE WHERE app=? AND business_id=? AND user_id=? AND is_read=FALSE"
            ).bind(app),
            Change::Read(id) => sqlx::query(
                "UPDATE hub_notifications SET is_read=TRUE WHERE id=? AND business_id=? AND user_id=?",
            ).bind(id),
            Change::ReadAll => sqlx::query(
                "UPDATE hub_notifications SET is_read=TRUE
                 WHERE business_id=? AND user_id=? AND is_read=FALSE",
            ),
            Change::Done(id) => sqlx::query(
                "UPDATE hub_notifications SET resolved_at=COALESCE(resolved_at,CURRENT_TIMESTAMP), is_read=TRUE
                 WHERE id=? AND business_id=? AND user_id=? AND needs_action=TRUE",
            ).bind(id),
            Change::Snooze(id, until) => {
                let matched = sqlx::query(
                    "UPDATE hub_notifications SET snoozed_until=?, is_read=FALSE
                     WHERE id=? AND business_id=? AND user_id=?",
                )
                    .bind(until.map(|end| end.naive_utc()))
                    .bind(id)
                    .bind(business)
                    .bind(user)
                    .execute(&self.0).await?.rows_affected();
                if matched == 0 {
                    return Err(InboxError::NotFound);
                }
                return Ok(matched);
            }
            Change::Bulk(action, ids) => return self.bulk(recipient, action, ids).await,
            Change::Pause { until, release } => {
                let mut tx = self.0.begin().await?;
                sqlx::query("INSERT INTO hub_notification_settings (business_id,user_id,paused_until)
                    VALUES (?,?,?) ON DUPLICATE KEY UPDATE paused_until=VALUES(paused_until)")
                    .bind(business)
                    .bind(user)
                    .bind(until.map(|end| end.naive_utc()))
                    .execute(&mut *tx).await?;
                for sql in [
                    "UPDATE hub_notifications SET email_due_at=GREATEST(created_at + INTERVAL 5 MINUTE,?)
                     WHERE business_id=? AND user_id=? AND emailed_at IS NULL AND email_due_at>?",
                    "UPDATE hub_notifications SET push_due_at=GREATEST(created_at + INTERVAL 1 MINUTE,?)
                     WHERE business_id=? AND user_id=? AND pushed_at IS NULL AND push_due_at>?",
                ] {
                    sqlx::query(sql)
                        .bind(release.naive_utc())
                        .bind(business)
                        .bind(user)
                        .bind(release.naive_utc())
                        .execute(&mut *tx).await?;
                }
                tx.commit().await?;
                return Ok(0);
            }
        };
        Ok(statement
            .bind(business)
            .bind(user)
            .execute(&self.0)
            .await?
            .rows_affected())
    }
}

pub struct SqlxProfiles(pub MySqlPool);
fn secret_hash(endpoint: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(endpoint.trim().as_bytes()))
}

#[async_trait::async_trait]
impl ProfileStore for SqlxProfiles {
    async fn subscribe(
        &self,
        user: i64,
        sub: onion_platform::webpush::Subscription,
    ) -> sqlx::Result<()> {
        let hash = secret_hash(&sub.endpoint);
        let mut tx = self.0.begin().await?;
        sqlx::query(
            "DELETE FROM hub_notification_push_subscriptions WHERE endpoint_hash=? AND user_id<>?",
        )
        .bind(&hash)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO hub_notification_push_subscriptions(user_id,endpoint,endpoint_hash,p256dh,auth) VALUES(?,?,?,?,?)
            ON DUPLICATE KEY UPDATE endpoint=VALUES(endpoint),p256dh=VALUES(p256dh),auth=VALUES(auth),updated_at=CURRENT_TIMESTAMP")
            .bind(user).bind(sub.endpoint).bind(hash).bind(sub.p256dh).bind(sub.auth).execute(&mut *tx).await?;
        let ids=sqlx::query_scalar::<_,i64>("SELECT id FROM hub_notification_push_subscriptions WHERE user_id=? ORDER BY updated_at DESC,id DESC FOR UPDATE")
            .bind(user).fetch_all(&mut *tx).await?;
        for id in ids.into_iter().skip(10) {
            sqlx::query("DELETE FROM hub_notification_push_subscriptions WHERE user_id=? AND id=?")
                .bind(user)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await
    }
    async fn unsubscribe(&self, user: i64, endpoint: &str) -> sqlx::Result<()> {
        sqlx::query(
            "DELETE FROM hub_notification_push_subscriptions WHERE user_id=? AND endpoint_hash=?",
        )
        .bind(user)
        .bind(secret_hash(endpoint))
        .execute(&self.0)
        .await?;
        Ok(())
    }
    async fn language(&self, user: i64) -> Result<Option<(String, bool)>, ProfileError> {
        sqlx::query_as(
            "SELECT CAST(language AS CHAR), chosen_at IS NOT NULL FROM hub_notification_profiles WHERE user_id = ?",
        )
        .bind(user)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| ProfileError::Storage)
    }
    async fn save(&self, user: i64, language: &str, chosen: bool) -> Result<(), ProfileError> {
        let sql = if chosen {
            "INSERT INTO hub_notification_profiles (user_id, language, chosen_at) VALUES (?, ?, CURRENT_TIMESTAMP)
             ON DUPLICATE KEY UPDATE language = VALUES(language), chosen_at = VALUES(chosen_at)"
        } else {
            "INSERT INTO hub_notification_profiles (user_id, language) VALUES (?, ?)
             ON DUPLICATE KEY UPDATE language = IF(chosen_at IS NULL, VALUES(language), language)"
        };
        sqlx::query(sql)
            .bind(user)
            .bind(language)
            .execute(&self.0)
            .await
            .map_err(|_| ProfileError::Storage)?;
        Ok(())
    }
}

pub struct SqlxUnsubscribeLinks(pub MySqlPool);

#[async_trait::async_trait]
impl UnsubscribeLinks for SqlxUnsubscribeLinks {
    async fn delete_before(&self, cutoff: DateTime<Utc>) -> Result<(), String> {
        sqlx::query(
            "DELETE FROM hub_notification_unsubscribe_tokens WHERE created_at < ? LIMIT 5000",
        )
        .bind(cutoff.naive_utc())
        .execute(&self.0)
        .await
        .map_err(|err| err.to_string())?;
        Ok(())
    }
}
