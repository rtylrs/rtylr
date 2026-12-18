use crate::{
    application::Repository,
    domain::{digits, Lead},
};
use onion_platform::{config::env_trimmed, tenant::active_users};
use sqlx::MySqlPool;
pub struct SqlSales(pub MySqlPool);
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires isolated MySQL"]
    async fn capture_targets_only_the_configured_workspace_and_deduplicates_activation(
    ) -> sqlx::Result<()> {
        let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/sales").await?;
        sqlx::raw_sql("CREATE TABLE businesses(id BIGINT PRIMARY KEY,owner_id BIGINT,name TEXT,slug VARCHAR(64) UNIQUE,is_active BOOLEAN);
            INSERT INTO businesses VALUES(1,10,'CRM','voxire',TRUE),(2,20,'Venue','venue',TRUE);
            CREATE TABLE users(id BIGINT PRIMARY KEY,full_name TEXT,email TEXT);
            INSERT INTO users VALUES(10,NULL,'crm@example.invalid'),(20,'Ada A Test','Venue@example.invalid'),(21,'Inactive','inactive@example.invalid');
            CREATE TABLE authorization_business_members(business_id BIGINT,user_id BIGINT,status TEXT);
            INSERT INTO authorization_business_members VALUES(2,21,'revoked');
            CREATE TABLE config(business_id BIGINT,site_name TEXT,contact_email TEXT,contact_number TEXT);
            INSERT INTO config VALUES(2,' Venue Name ',NULL,'+1 234');
            CREATE TABLE crm_leads(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,first_name TEXT,last_name TEXT,job_title TEXT,email TEXT,phone TEXT,phone_digits TEXT,company_name TEXT,website TEXT,source TEXT,status TEXT,billing TEXT,notes TEXT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);").execute(&pool).await?;
        let repo = SqlSales(pool.clone());
        assert_eq!(repo.reps(1).await?, [(10, String::new())]);
        assert_eq!(repo.reps(2).await?, [(20, "Ada A Test".into())]);
        assert!(repo.capture(1).await?.is_none());
        let (a, b) = tokio::try_join!(repo.capture(2), repo.capture(2))?;
        assert_ne!(a.is_some(), b.is_some());
        let stored = sqlx::query_as::<_, (i64, i64, String, String, String, String)>(
            "SELECT business_id,owner_id,company_name,last_name,email,phone_digits FROM crm_leads",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(
            stored,
            (
                1,
                10,
                "Venue Name".into(),
                "A Test".into(),
                "venue@example.invalid".into(),
                "1234".into()
            )
        );
        Ok(())
    }
}
#[async_trait::async_trait]
impl Repository for SqlSales {
    async fn reps(&self, business: i64) -> sqlx::Result<Vec<(i64, String)>> {
        Ok(active_users(&self.0, business)
            .await?
            .into_iter()
            .map(|(id, name, _)| (id, name))
            .collect())
    }
    async fn capture(&self, venue: i64) -> sqlx::Result<Option<(i64, i64, Lead)>> {
        let configured = env_trimmed("VOXIRE_CRM_BUSINESS_ID")
            .parse::<i64>()
            .ok()
            .filter(|id| *id > 0);
        let slug = env_trimmed("VOXIRE_CRM_BUSINESS_SLUG");
        let mut tx = self.0.begin().await?;
        let target=sqlx::query_as::<_,(i64,i64)>("SELECT id,COALESCE(owner_id,0) FROM businesses WHERE is_active=TRUE AND (id=? OR (? IS NULL AND slug=?)) LIMIT 1 FOR UPDATE")
            .bind(configured).bind(configured).bind(if slug.is_empty(){"voxire"}else{&slug}).fetch_optional(&mut *tx).await?;
        let Some((business, owner)) = target else {
            return Ok(None);
        };
        if owner <= 0 || business == venue {
            return Ok(None);
        }
        let (name,site,slug,email,phone,full,account)=sqlx::query_as::<_,(String,String,String,String,String,String,String)>("SELECT b.name,COALESCE(c.site_name,''),COALESCE(b.slug,''),COALESCE(c.contact_email,''),COALESCE(c.contact_number,''),COALESCE(u.full_name,''),COALESCE(u.email,'') FROM businesses b LEFT JOIN config c ON c.business_id=b.id LEFT JOIN users u ON u.id=b.owner_id WHERE b.id=? AND b.is_active=TRUE LIMIT 1").bind(venue).fetch_one(&mut *tx).await?;
        let mut parts = if full.trim().is_empty() {
            &account
        } else {
            &full
        }
        .split_whitespace();
        let mut lead = Lead {
            first: parts.next().unwrap_or_default().into(),
            last: parts.collect::<Vec<_>>().join(" "),
            company: if site.trim().is_empty() { name } else { site },
            email: if email.trim().is_empty() {
                account
            } else {
                email
            },
            phone,
            source: "rennili".into(),
            website: if slug.trim().is_empty() {
                String::new()
            } else {
                format!("https://rennili.rtylr.com/{}", slug.trim())
            },
            notes: format!("Signed up for free Rennili pager (business #{venue})"),
        };
        lead.normalize()
            .map_err(|_| sqlx::Error::Protocol("invalid venue contact".into()))?;
        let search = if lead.email.is_empty() {
            &lead.company
        } else {
            &lead.email
        };
        if !search.is_empty() {
            let pattern = format!("%{search}%");
            let phone = digits(search);
            let matches=sqlx::query_as::<_,(String,String)>("SELECT COALESCE(email,''),company_name FROM crm_leads WHERE business_id=? AND source=? AND (company_name LIKE ? OR CONCAT_WS(' ',first_name,last_name) LIKE ? OR email LIKE ? OR job_title LIKE ? OR phone_digits LIKE ?) ORDER BY created_at DESC,id DESC LIMIT 20")
                .bind(business).bind(&lead.source).bind(&pattern).bind(&pattern).bind(&pattern).bind(&pattern).bind((phone.len()>=3).then(||format!("%{phone}%"))).fetch_all(&mut *tx).await?;
            if matches.iter().any(|(email, company)| {
                if lead.email.is_empty() {
                    company.to_lowercase() == lead.company.to_lowercase()
                } else {
                    email.to_lowercase() == lead.email
                }
            }) {
                return Ok(None);
            }
        }
        let result=sqlx::query("INSERT INTO crm_leads(owner_id,business_id,first_name,last_name,email,phone,phone_digits,company_name,website,source,status,billing,notes) VALUES(?,?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),?,NULLIF(?,''),?,'new','one_time',NULLIF(?,''))")
            .bind(owner).bind(business).bind(&lead.first).bind(&lead.last).bind(&lead.email).bind(&lead.phone).bind(digits(&lead.phone)).bind(&lead.company).bind(&lead.website).bind(&lead.source).bind(&lead.notes).execute(&mut *tx).await?;
        let id = i64::try_from(result.last_insert_id())
            .map_err(|_| sqlx::Error::Protocol("lead id overflow".into()))?;
        tx.commit().await?;
        Ok(Some((business, id, lead)))
    }
}
