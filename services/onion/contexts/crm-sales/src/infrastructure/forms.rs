//! People who ask for something on a website form become leads.
use super::{imports::fill, target, write, Lead};
use crate::domain::phone;
use sqlx::MySqlConnection;

pub struct Submission {
    pub lead: Lead,
    /// A signup that asks for nothing yet waits in nurture.
    pub nurture: bool,
    /// Logged on the lead when the person is already known.
    pub activity: String,
    pub received: chrono::NaiveDateTime,
    /// A new request puts a nurtured lead back in New. An old one, copied
    /// late, must not undo what the team decided since.
    pub fresh: bool,
}
pub struct Received {
    pub business: i64,
    pub id: i64,
    pub title: String,
    pub source: String,
}

/// Saves one form in the configured workspace, or returns None when there is
/// no such workspace. The caller owns the transaction, so it can mark the form
/// as copied together with the lead.
pub async fn receive(tx: &mut MySqlConnection, form: Submission) -> sqlx::Result<Option<Received>> {
    let Some((business, owner)) = target(tx).await? else {
        return Ok(None);
    };
    let mut lead = form.lead;
    lead.normalize()
        .map_err(|_| sqlx::Error::Protocol("invalid form contact".into()))?;
    let known = match known(tx, business, &lead).await? {
        Some(id) => Some(sqlx::query_as::<_, (i64, String, Option<i64>)>("SELECT id,CAST(status AS CHAR),customer_id FROM crm_leads WHERE business_id=? AND id=? FOR UPDATE")
            .bind(business).bind(id).fetch_one(&mut *tx).await?),
        None => None,
    };
    let id = if let Some((id, status, customer)) = known {
        // The request is logged below, so it does not also become the notes.
        lead.notes.clear();
        // A newsletter lead is named after its email until the person gives a name.
        sqlx::query("UPDATE crm_leads SET first_name=NULL WHERE business_id=? AND id=? AND first_name=email AND ?<>email")
            .bind(business).bind(id).bind(&lead.first).execute(&mut *tx).await?;
        fill(tx, business, id, &lead).await?;
        sqlx::query("UPDATE crm_leads SET last_activity_at=GREATEST(COALESCE(last_activity_at,?),?) WHERE business_id=? AND id=?")
            .bind(form.received).bind(form.received).bind(business).bind(id).execute(&mut *tx).await?;
        if status == "nurture" && !form.nurture && form.fresh {
            sqlx::query("UPDATE crm_leads SET status='new' WHERE business_id=? AND id=?")
                .bind(business)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("INSERT INTO crm_touchpoints(owner_id,business_id,lead_id,customer_id,type,notes,created_by,occurred_at) VALUES(?,?,?,?,'note',?,?,?)")
            .bind(owner).bind(business).bind(id).bind(customer).bind(&form.activity).bind(owner).bind(form.received)
            .execute(&mut *tx).await?;
        id
    } else {
        let id = write(tx, business, owner, None, &lead).await?;
        sqlx::query("UPDATE crm_leads SET status=?,created_at=? WHERE business_id=? AND id=?")
            .bind(if form.nurture { "nurture" } else { "new" })
            .bind(form.received)
            .bind(business)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        id
    };
    Ok(Some(Received {
        business,
        id,
        title: lead.display_name(),
        source: lead.source,
    }))
}

/// The lead of this person, by email and then by phone.
async fn known(tx: &mut MySqlConnection, business: i64, lead: &Lead) -> sqlx::Result<Option<i64>> {
    if !lead.email.is_empty() {
        let id = sqlx::query_scalar(
            "SELECT id FROM crm_leads WHERE business_id=? AND email=? ORDER BY id LIMIT 1",
        )
        .bind(business)
        .bind(&lead.email)
        .fetch_optional(&mut *tx)
        .await?;
        if id.is_some() {
            return Ok(id);
        }
    }
    if lead.phone.is_empty() {
        return Ok(None);
    }
    let leads = sqlx::query_as::<_, (String, i64)>("SELECT phone,id FROM crm_leads WHERE business_id=? AND phone IS NOT NULL AND RIGHT(phone_digits,7)=? ORDER BY id")
        .bind(business).bind(phone::tail(&lead.phone)).fetch_all(tx).await?;
    Ok(phone::find(
        &lead.phone,
        leads.iter().map(|(phone, id)| (phone.as_str(), *id)),
    ))
}
