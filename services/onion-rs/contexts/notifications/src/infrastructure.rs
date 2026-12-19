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
const NOTICE_SELECT:&str="SELECT n.id,n.owner_id,n.business_id,n.user_id,\
        CAST(n.app AS CHAR) AS app,CAST(n.event_type AS CHAR) AS event_type,\
        n.title,n.body,n.`type`,n.actor_id,\
        CAST(n.subject_type AS CHAR) AS subject_type,n.subject_id,n.subject_title,\
        n.context_label,CAST(n.context_color AS CHAR) AS context_color,\
        CAST(n.dedupe_key AS CHAR) AS dedupe_key,\
        n.is_read,n.needs_action,n.resolved_at,n.snoozed_until,n.show_in_app,\
        n.email_wanted,n.email_due_at,n.emailed_at,n.push_wanted,n.push_due_at,\
        n.pushed_at,n.breakthrough,n.link,n.created_at,\
        CAST(n.created_at AS DATETIME(6)) creation_time,\
        CAST(n.resolved_at IS NOT NULL AS SIGNED) handled,\
        (SELECT COALESCE(NULLIF(u.full_name,''),u.email) FROM users u JOIN businesses b ON b.id=n.business_id
         WHERE u.id=n.actor_id AND (b.owner_id=u.id OR u.business_id=b.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id))) display_name";
mod email;
mod push;
use crate::domain::preferences::{defaults, Choices};
use voxie_contracts::contracts::hub::notification::v1::types::{
    DeliverySettings, PreferenceChoice,
};
#[cfg(test)]
mod tests;

impl SqlxInbox {
    async fn delivery_settings(&self, r: Recipient) -> sqlx::Result<DeliverySettings> {
        let delivery=sqlx::query_as::<_,(String,String,String,bool,String,String,i64,Option<String>)>("SELECT CAST(email_mode AS CHAR),CAST(digest_time AS CHAR),CAST(timezone AS CHAR),quiet_enabled,CAST(quiet_start AS CHAR),CAST(quiet_end AS CHAR),CAST(quiet_days AS SIGNED),
            CAST(IF(paused_until>UTC_TIMESTAMP(),DATE_FORMAT(paused_until,'%Y-%m-%dT%H:%i:%sZ'),NULL) AS CHAR) FROM hub_notification_settings WHERE business_id=? AND user_id=?")
            .bind(r.business).bind(r.user).fetch_optional(&self.0).await?.map(|(email_mode,digest_time,timezone,quiet_enabled,quiet_start,quiet_end,days,paused_until)|
                DeliverySettings{email_mode,digest_time,timezone,quiet_enabled,quiet_start,quiet_end,quiet_days:days as i32,paused_until}).unwrap_or_else(defaults);
        Ok(delivery)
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
        let mut tx = self.0.begin().await?;
        let mut users=sqlx::query_scalar::<_,i64>("SELECT user_id FROM hub_notifications WHERE business_id=? AND app=? AND subject_type=? AND subject_id=? AND needs_action=TRUE AND resolved_at IS NULL AND (? IS NULL OR user_id=?) AND (? IS NULL OR event_type=?) FOR UPDATE")
            .bind(res.business).bind(res.app).bind(res.subject_type).bind(res.id).bind(res.user).bind(res.user).bind(res.event).bind(res.event).fetch_all(&mut *tx).await?;
        if !users.is_empty() {
            sqlx::query("UPDATE hub_notifications SET resolved_at=CURRENT_TIMESTAMP,is_read=TRUE WHERE business_id=? AND app=? AND subject_type=? AND subject_id=? AND needs_action=TRUE AND resolved_at IS NULL AND (? IS NULL OR user_id=?) AND (? IS NULL OR event_type=?)")
                .bind(res.business).bind(res.app).bind(res.subject_type).bind(res.id).bind(res.user).bind(res.user).bind(res.event).bind(res.event).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        users.sort_unstable();
        users.dedup();
        Ok(users)
    }
    async fn create_event(
        &self,
        e: &crate::domain::Event,
        user: i64,
        push: bool,
    ) -> sqlx::Result<bool> {
        use crate::domain::{preferences::resolve, schedule::hold_until};
        let r = Recipient {
            business: e.business,
            user,
        };
        let Some(owner)=sqlx::query_scalar::<_,i64>("SELECT owner_id FROM businesses b WHERE b.id=? AND b.is_active=TRUE AND (b.owner_id=? OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=? AND m.status='active'))")
            .bind(e.business).bind(user).bind(user).fetch_optional(&self.0).await? else{return Ok(false)};
        if e.subject_id>0&&!e.subject_type.is_empty()&&sqlx::query("SELECT 1 FROM hub_notification_mutes WHERE business_id=? AND user_id=? AND app=? AND subject_type=? AND subject_id=?")
            .bind(e.business).bind(user).bind(&e.app).bind(&e.subject_type).bind(e.subject_id).fetch_optional(&self.0).await?.is_some(){return Ok(false)}
        let (personal, workspace, settings) = self.settings(r).await?;
        let (resolved, _) = resolve(personal, workspace);
        let enabled = |channel: &str| {
            resolved
                .iter()
                .find(|p| p.event_type == e.event && p.channel == channel)
                .map_or(channel == "in_app", |p| p.enabled)
        };
        let (visible, email, push) = (enabled("in_app"), enabled("email"), push && enabled("push"));
        if !visible && !email && !push {
            return Ok(false);
        }
        let through = (email || push)
            && e.actor > 0
            && matches!(e.event.rsplit('.').next(), Some("assigned" | "mentioned"))
            && self
                .people(r, None)
                .await?
                .is_some_and(|ids| ids.contains(&e.actor));
        let now = Utc::now();
        let due = |minutes| {
            let at = now + chrono::TimeDelta::minutes(minutes);
            (if through {
                at
            } else {
                hold_until(&settings, at)
            })
            .naive_utc()
        };
        let inserted=sqlx::query("INSERT INTO hub_notifications(owner_id,business_id,user_id,app,event_type,title,body,type,actor_id,subject_type,subject_id,subject_title,context_label,context_color,dedupe_key,link,needs_action,show_in_app,email_wanted,email_due_at,push_wanted,push_due_at,breakthrough)
            VALUES(?,?,?,?,?,?,NULLIF(?,''),?,?,?,?,?,?,?,NULLIF(?,''),NULLIF(?,''),?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE id=id")
            .bind(owner).bind(e.business).bind(user).bind(&e.app).bind(&e.event).bind(&e.title).bind(&e.body)
            .bind(match e.event.as_str(){"flow.task.status_changed"|"flow.task.unblocked"=>"status_change","flow.task.mentioned"=>"mention","flow.task.commented"=>"comment","flow.task.keyword"=>"keyword",_=>"info"})
            .bind((e.actor>0).then_some(e.actor)).bind(&e.subject_type).bind((e.subject_id>0).then_some(e.subject_id)).bind(&e.subject_title).bind(&e.context).bind(&e.color).bind(&e.dedupe).bind(&e.link).bind(e.needs_action).bind(visible).bind(email).bind((email&&settings.email_mode!="digest").then(||due(5))).bind(push).bind(push.then(||due(1))).bind(through).execute(&self.0).await?;
        Ok(visible && inserted.last_insert_id() > 0)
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
        Ok((own, workspace, self.delivery_settings(r).await?))
    }
    async fn save_settings(
        &self,
        r: Recipient,
        workspace: bool,
        choices: Vec<PreferenceChoice>,
        delivery: Option<DeliverySettings>,
    ) -> sqlx::Result<()> {
        if !choices.is_empty() {
            let mut tx = self.0.begin().await?;
            for c in choices {
                if workspace {
                    sqlx::query("INSERT INTO hub_notification_defaults(business_id,event_type,channel,enabled,updated_by) VALUES(?,?,?,?,?) ON DUPLICATE KEY UPDATE enabled=VALUES(enabled),updated_by=VALUES(updated_by)")
                        .bind(r.business).bind(c.event_type).bind(c.channel).bind(c.enabled).bind(r.user).execute(&mut *tx).await?;
                } else {
                    sqlx::query("INSERT INTO hub_notification_preferences(business_id,user_id,event_type,channel,enabled) VALUES(?,?,?,?,?) ON DUPLICATE KEY UPDATE enabled=VALUES(enabled)")
                        .bind(r.business).bind(r.user).bind(c.event_type).bind(c.channel).bind(c.enabled).execute(&mut *tx).await?;
                }
            }
            tx.commit().await?;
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
        for word in &values {
            sqlx::query("INSERT IGNORE INTO hub_notification_keywords(business_id,user_id,keyword) VALUES(?,?,?)")
                .bind(r.business).bind(r.user).bind(word).execute(&mut *tx).await?;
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
        for id in &ids {
            if sqlx::query("SELECT id FROM businesses b WHERE b.id=? AND COALESCE(b.is_active,TRUE)=TRUE AND (b.owner_id=? OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.user_id=? AND m.business_id=b.id AND m.status='active'))")
                .bind(r.business).bind(id).bind(id).fetch_optional(&mut *tx).await?.is_none(){return Ok(None)}
        }
        sqlx::query(
            "DELETE FROM hub_notification_important_people WHERE business_id=? AND user_id=?",
        )
        .bind(r.business)
        .bind(r.user)
        .execute(&mut *tx)
        .await?;
        for id in &ids {
            sqlx::query("INSERT IGNORE INTO hub_notification_important_people(business_id,user_id,person_id) VALUES(?,?,?)")
                .bind(r.business).bind(r.user).bind(id).execute(&mut *tx).await?;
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
    async fn language(&self, user: i64) -> Result<Option<String>, ProfileError> {
        sqlx::query_scalar(
            "SELECT CAST(language AS CHAR) FROM hub_notification_profiles WHERE user_id = ?",
        )
        .bind(user)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| ProfileError::Storage)
    }
    async fn save(&self, user: i64, language: &str) -> Result<(), ProfileError> {
        sqlx::query("INSERT INTO hub_notification_profiles (user_id, language) VALUES (?, ?) ON DUPLICATE KEY UPDATE language = VALUES(language)")
            .bind(user).bind(language).execute(&self.0).await.map_err(|_|ProfileError::Storage)?;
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
