use crate::{application::Repository, customer::*, dashboard::*, domain};
use onion_platform::search::prefix;
use sqlx::{mysql::MySqlRow, MySql, MySqlPool, QueryBuilder, Row};
use std::collections::HashSet;

pub struct SqlCustomers(pub MySqlPool);
#[cfg(test)]
mod index_tests;
mod loyalty;
#[cfg(test)]
#[tokio::test]
#[ignore = "requires isolated MySQL fixture"]
async fn customer_filters_and_active_counts_are_tenant_scoped() -> sqlx::Result<()> {
    let repo =
        SqlCustomers(MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/customers").await?);
    sqlx::raw_sql("CREATE TABLE businesses(id BIGINT,timezone TEXT,is_active BOOLEAN);
    CREATE TABLE crm_customers(id BIGINT PRIMARY KEY,owner_id BIGINT,business_id BIGINT,first_name TEXT,last_name TEXT,email TEXT,phone TEXT,date_of_birth DATE,gender ENUM('male','female'),address TEXT,city TEXT,country TEXT,loyalty_points INT,total_spent DECIMAL(10,2),visit_count INT,last_visit_at TIMESTAMP NULL,loyalty_tier ENUM('gold','silver'),tags JSON,notes TEXT,consent JSON,is_active BOOLEAN,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,updated_at TIMESTAMP NULL,FULLTEXT(first_name,last_name,email,phone));
    INSERT INTO businesses VALUES(1,'UTC',TRUE);
    INSERT INTO crm_customers(id,owner_id,business_id,first_name,loyalty_points,total_spent,loyalty_tier,tags,consent,is_active) VALUES
    (1,10,1,'Alice',2,12.35,'gold',JSON_ARRAY('staff'),JSON_OBJECT('email',true),TRUE),
    (2,10,1,'Alicia',NULL,NULL,NULL,NULL,NULL,FALSE),
    (3,20,2,'Alice',3,50,'gold',JSON_ARRAY('staff'),NULL,TRUE)").execute(&repo.0).await?;
    let page = repo
        .list(
            1,
            ListCustomersRequest {
                search: "Ali".into(),
                tier: "gold".into(),
                tag: "staff".into(),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!((page.total, page.page, page.page_size), (1, 1, 20));
    assert_eq!(page.customers[0].consent.get("email"), Some(&true));
    assert!(repo.get(1, 3).await?.is_none());
    let other = repo.get(1, 2).await?.unwrap();
    assert_eq!(other.updated_at, "0001-01-01T00:00:00Z");
    assert!(other.tags.is_empty());
    let stats = repo.dashboard(1).await?;
    assert_eq!(
        (
            stats.total_customers,
            stats.new_this_month,
            stats.active_loyalty_members
        ),
        (1, 2, 1)
    );
    assert_eq!(stats.top_customers[0].total_spent, 12.35);
    sqlx::query("ALTER TABLE crm_customers MODIFY id BIGINT AUTO_INCREMENT,MODIFY loyalty_tier ENUM('bronze','silver','gold')").execute(&repo.0).await?;
    let id = repo
        .create(
            1,
            10,
            CreateCustomerRequest {
                first_name: "Grace".into(),
                date_of_birth: "2000-02-29".into(),
                ..Default::default()
            },
            false,
            false,
        )
        .await?;
    let mut created = repo.get(1, id).await?.unwrap();
    assert_eq!(created.loyalty_tier, "bronze");
    created.first_name = "Ada".into();
    created.loyalty_tier = "silver".into();
    assert!(!repo.update(2, created.clone()).await?);
    assert!(repo.update(1, created).await?);
    let updated = repo.get(1, id).await?.unwrap();
    assert_eq!(updated.date_of_birth.as_deref(), Some("2000-02-29"));
    assert_eq!(updated.loyalty_tier, "silver");
    assert_eq!(updated.first_name, "Ada");
    assert!(!repo.delete(2, 1).await?);
    assert!(repo.delete(1, 1).await.is_err());
    assert!(repo.get(1, 1).await?.is_some());
    for table in PURGE.iter().chain(DETACH) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE TABLE {table}(business_id BIGINT,customer_id BIGINT); INSERT INTO {table} VALUES (1,1),(2,1)"))).execute(&repo.0).await?;
    }
    sqlx::raw_sql("ALTER TABLE crm_customer_timeline ADD id BIGINT AUTO_INCREMENT PRIMARY KEY,ADD type TEXT,ADD description TEXT,ADD metadata JSON,ADD created_at TIMESTAMP NULL;
    UPDATE crm_customer_timeline SET type='visit',created_at='2026-01-01 00:00:00';
    INSERT INTO crm_customer_timeline(business_id,customer_id,type,created_at) VALUES(1,1,'sale','2026-01-01 00:00:00')").execute(&repo.0).await?;
    let first = repo.timeline(1, 1, None, 1).await?;
    assert_eq!(first.entries[0].r#type, "sale");
    let next = domain::cursor(&first.next_cursor.unwrap()).unwrap();
    let second = repo.timeline(1, 1, Some(next), 1).await?;
    assert_eq!(second.entries[0].r#type, "visit");
    assert!(second.next_cursor.is_none());
    sqlx::raw_sql("ALTER TABLE crm_loyalty_transactions ADD id BIGINT AUTO_INCREMENT PRIMARY KEY,ADD owner_id BIGINT DEFAULT 10,ADD type ENUM('earn','redeem') DEFAULT 'earn',ADD points INT DEFAULT 1,ADD balance_before INT DEFAULT 0,ADD balance_after INT DEFAULT 1,ADD description TEXT,ADD reference_id BIGINT,ADD reference_type TEXT,ADD created_at TIMESTAMP NULL;
        INSERT INTO crm_loyalty_transactions(business_id,customer_id,created_at) VALUES(1,2,'2026-01-01 00:00:00')").execute(&repo.0).await?;
    let all = repo.transactions(1, 0, 1, 1).await?;
    assert_eq!(all.total, 2);
    assert_eq!(all.transactions[0].customer_id, 2);
    let filtered = repo.transactions(1, 1, 1, 10).await?;
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.transactions[0].reference_id, None);
    assert!(matches!(
        repo.merge(1, 10, 1, 3).await,
        Err(sqlx::Error::RowNotFound)
    ));
    sqlx::raw_sql(
        "ALTER TABLE crm_customer_timeline ADD owner_id BIGINT;
    UPDATE crm_customers SET loyalty_points=2147483647,total_spent=1.05 WHERE id=2",
    )
    .execute(&repo.0)
    .await?;
    repo.merge(1, 10, 1, 2).await?;
    assert!(repo.get(1, 2).await?.is_none());
    let merged = repo.get(1, 1).await?.unwrap();
    assert_eq!(merged.loyalty_points, i64::from(i32::MAX));
    assert_eq!(merged.total_spent, 13.40);
    assert_eq!(repo.transactions(1, 1, 1, 10).await?.total, 2);
    sqlx::query("CREATE TABLE crm_loyalty_config(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT UNIQUE,is_enabled BOOLEAN,points_per_currency_unit DECIMAL(5,2),currency_per_point DECIMAL(8,4),bronze_min INT,silver_min INT,gold_min INT,platinum_min INT,bronze_discount_pct DECIMAL(5,2),silver_discount_pct DECIMAL(5,2),gold_discount_pct DECIMAL(5,2),platinum_discount_pct DECIMAL(5,2),points_expiry_days INT,updated_at TIMESTAMP NULL)").execute(&repo.0).await?;
    assert!(!repo.config(1).await?.is_enabled);
    let mut input = crate::loyalty::UpdateLoyaltyConfigRequest {
        is_enabled: true,
        silver_min: Some(20),
        currency_per_point: Some(0.0123),
        ..Default::default()
    };
    repo.set_config(1, 10, input.clone()).await?;
    input.silver_min = Some(10);
    repo.set_config(1, 11, input).await?;
    let cfg = repo.config(1).await?;
    assert_eq!(
        (cfg.owner_id, cfg.silver_min, cfg.currency_per_point),
        (10, 10, 0.0123)
    );
    let award = domain::Points {
        customer_id: 1,
        points: 10,
        ..Default::default()
    };
    assert!(matches!(
        repo.points(1, 10, &award, false, &cfg).await,
        Err(domain::PointsError::Capacity)
    ));
    assert!(matches!(
        repo.points(2, 10, &award, false, &cfg).await,
        Err(domain::PointsError::Missing)
    ));
    sqlx::query("UPDATE crm_customers SET loyalty_points=0,visit_count=0 WHERE id=1")
        .execute(&repo.0)
        .await?;
    repo.points(1, 10, &award, false, &cfg).await.unwrap();
    assert_eq!(repo.get(1, 1).await?.unwrap().loyalty_tier, "silver");
    let (a, b) = tokio::join!(
        repo.points(1, 10, &award, true, &cfg),
        repo.points(1, 11, &award, true, &cfg)
    );
    assert!(matches!(
        (a, b),
        (Ok(()), Err(domain::PointsError::Insufficient))
            | (Err(domain::PointsError::Insufficient), Ok(()))
    ));
    assert_eq!(repo.transactions(1, 1, 1, 10).await?.total, 4);
    repo.visit(1, 10, 1, 1.25).await?;
    let visited = repo.get(1, 1).await?.unwrap();
    assert_eq!(
        (
            visited.loyalty_points,
            visited.visit_count,
            visited.total_spent
        ),
        (0, 1, 14.65)
    );
    sqlx::query("CREATE TABLE crm_loyalty_tiers(id BIGINT AUTO_INCREMENT PRIMARY KEY,owner_id BIGINT,business_id BIGINT,name VARCHAR(100),min_points INT,discount_pct DECIMAL(5,2),perks JSON,sort_order INT,created_at TIMESTAMP NULL,updated_at TIMESTAMP NULL)").execute(&repo.0).await?;
    let mut tier = crate::loyalty::CreateLoyaltyTierRequest {
        name: " Bronze ".into(),
        perks: "[]".into(),
        ..Default::default()
    };
    let tid = repo.save_tier(1, 10, None, tier.clone()).await.unwrap();
    assert!(matches!(
        repo.remove_tier(1, tid).await,
        Err(domain::TierError::InUse)
    ));
    assert!(matches!(
        repo.remove_tier(2, tid).await,
        Err(domain::TierError::Missing)
    ));
    tier.name = "Gold".into();
    repo.save_tier(1, 10, Some(tid), tier).await.unwrap();
    assert_eq!(repo.tiers(1, None).await?.0[0].name, "Gold");
    repo.remove_tier(1, tid).await.unwrap();
    let members = repo.members(1, 50, 0).await?;
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].initials, "A");
    sqlx::query("CREATE TABLE crm_loyalty_rewards(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,name TEXT,description TEXT,category TEXT,points_cost INT,stock INT,icon TEXT,active BOOLEAN)").execute(&repo.0).await?;
    let reward = |id| domain::Reward {
        id,
        name: "Coffee".into(),
        points_cost: 20,
        ..Default::default()
    };
    let rid = repo.save_reward(1, 10, reward(0)).await?.unwrap();
    assert_eq!(repo.rewards(1, true).await?[0].stock, None);
    assert_eq!(repo.save_reward(2, 10, reward(rid)).await?, None);
    let mut changed = reward(rid);
    changed.active = Some(false);
    changed.stock = Some(0);
    assert_eq!(repo.save_reward(1, 10, changed).await?, Some(rid));
    assert!(repo.rewards(1, true).await?.is_empty());
    assert_eq!(repo.rewards(1, false).await?[0].stock, Some(0));
    assert!(repo.delete(1, 1).await?);
    assert!(repo.get(1, 1).await?.is_none());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT business_id FROM crm_customer_timeline")
            .fetch_all(&repo.0)
            .await?,
        [2]
    );
    assert_eq!(
        sqlx::query_scalar::<_, Option<i64>>(
            "SELECT customer_id FROM crm_deals ORDER BY business_id"
        )
        .fetch_all(&repo.0)
        .await?,
        [None, Some(1)]
    );
    Ok(())
}
const COLUMNS:&str="SELECT id,owner_id,first_name,last_name,email,phone,CAST(date_of_birth AS CHAR) dob,gender,address,city,country,loyalty_points,CAST(total_spent AS DOUBLE) spent,visit_count,DATE_FORMAT(last_visit_at,'%Y-%m-%dT%H:%i:%sZ') visited,loyalty_tier,tags,notes,consent,is_active,DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ') created,DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ') updated FROM crm_customers WHERE business_id=";

fn top(r: &MySqlRow) -> sqlx::Result<TopCustomer> {
    Ok(TopCustomer {
        id: r.try_get("id")?,
        first_name: r.try_get("first_name")?,
        last_name: r
            .try_get::<Option<String>, _>("last_name")?
            .unwrap_or_default(),
        email: r.try_get::<Option<String>, _>("email")?.unwrap_or_default(),
        loyalty_points: r
            .try_get::<Option<i64>, _>("loyalty_points")?
            .unwrap_or_default(),
        total_spent: r.try_get::<Option<f64>, _>("spent")?.unwrap_or_default(),
        loyalty_tier: r
            .try_get::<Option<String>, _>("loyalty_tier")?
            .unwrap_or_default(),
    })
}
fn record(r: MySqlRow) -> sqlx::Result<Customer> {
    let t = top(&r)?;
    let text = |name: &str| {
        r.try_get::<Option<String>, _>(name)
            .map(Option::unwrap_or_default)
    };
    let time = |name: &str| {
        r.try_get::<Option<String>, _>(name)
            .map(|v| v.unwrap_or_else(|| "0001-01-01T00:00:00Z".into()))
    };
    let json = |name: &str| {
        r.try_get::<Option<serde_json::Value>, _>(name)
            .map(Option::unwrap_or_default)
    };
    Ok(Customer {
        id: t.id,
        owner_id: r.try_get("owner_id")?,
        first_name: t.first_name,
        last_name: t.last_name,
        email: t.email,
        phone: text("phone")?,
        date_of_birth: r.try_get("dob")?,
        gender: text("gender")?,
        address: text("address")?,
        city: text("city")?,
        country: text("country")?,
        loyalty_points: t.loyalty_points,
        total_spent: t.total_spent,
        visit_count: r
            .try_get::<Option<i64>, _>("visit_count")?
            .unwrap_or_default(),
        last_visit_at: r.try_get("visited")?,
        loyalty_tier: t.loyalty_tier,
        tags: serde_json::from_value(json("tags")?).unwrap_or_default(),
        notes: text("notes")?,
        consent: serde_json::from_value(json("consent")?).unwrap_or_default(),
        is_active: r
            .try_get::<Option<bool>, _>("is_active")?
            .unwrap_or_default(),
        created_at: time("created")?,
        updated_at: time("updated")?,
    })
}
fn filter<'a>(base: &str, b: i64, f: &'a ListCustomersRequest) -> QueryBuilder<MySql> {
    let mut q = QueryBuilder::new(base.to_owned());
    q.push_bind(b);
    let search = f.search.trim();
    if !search.is_empty() {
        q.push(" AND (email=")
            .push_bind(search)
            .push(" OR phone=")
            .push_bind(search);
        let terms = prefix(search);
        if !terms.is_empty() {
            q.push(" OR MATCH(first_name,last_name,email,phone) AGAINST (")
                .push_bind(terms)
                .push(" IN BOOLEAN MODE)");
        }
        q.push(")");
    }
    if !f.tier.is_empty() {
        q.push(" AND loyalty_tier=").push_bind(&f.tier);
    }
    if !f.tag.is_empty() {
        q.push(" AND JSON_CONTAINS(tags,JSON_QUOTE(")
            .push_bind(&f.tag)
            .push("))");
    }
    q
}
const PURGE: &[&str] = &[
    "crm_campaign_sends",
    "crm_feedback",
    "crm_loyalty_transactions",
    "crm_customer_timeline",
];
const DETACH: &[&str] = &[
    "crm_contacts",
    "crm_leads",
    "crm_deals",
    "crm_touchpoints",
    "crm_contracts",
];
#[async_trait::async_trait]
impl Repository for SqlCustomers {
    async fn members(&self, b: i64, limit: i32, offset: i32) -> sqlx::Result<Vec<domain::Member>> {
        let rows=sqlx::query("SELECT id,CONCAT_WS(' ',first_name,COALESCE(last_name,'')) name,COALESCE(loyalty_points,0) points,COALESCE(loyalty_tier,'bronze') tier,COALESCE(visit_count,0) visits,
            COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') joined_at,
            COALESCE(DATE_FORMAT(COALESCE(last_visit_at,created_at),'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') last_active
            FROM crm_customers WHERE business_id=? AND is_active=TRUE AND (loyalty_points>0 OR visit_count>0) ORDER BY loyalty_points DESC,visit_count DESC LIMIT ? OFFSET ?").bind(b).bind(limit).bind(offset).fetch_all(&self.0).await?;
        rows.into_iter()
            .map(|r| {
                let name: String = r.try_get("name")?;
                // Convert the first UTF-8 byte of each word to a rune.
                let initials = name
                    .split_whitespace()
                    .take(2)
                    .map(|word| char::from(word.as_bytes()[0]))
                    .flat_map(char::to_uppercase)
                    .collect();
                Ok(domain::Member {
                    id: r.try_get("id")?,
                    name,
                    initials,
                    points: r.try_get("points")?,
                    tier: r.try_get("tier")?,
                    visits: r.try_get("visits")?,
                    joined_at: r.try_get("joined_at")?,
                    last_active: r.try_get("last_active")?,
                })
            })
            .collect()
    }
    async fn rewards(&self, b: i64, active: bool) -> sqlx::Result<Vec<domain::Reward>> {
        sqlx::query("SELECT id,name,COALESCE(description,'') description,COALESCE(category,'general') category,points_cost,stock,COALESCE(icon,'') icon,active FROM crm_loyalty_rewards WHERE business_id=? AND (?=FALSE OR active=TRUE) ORDER BY points_cost,id LIMIT 200")
            .bind(b).bind(active).fetch_all(&self.0).await?.into_iter().map(|r|Ok(domain::Reward{id:r.try_get("id")?,name:r.try_get("name")?,description:r.try_get("description")?,category:r.try_get("category")?,points_cost:r.try_get("points_cost")?,stock:r.try_get("stock")?,icon:r.try_get("icon")?,active:r.try_get::<Option<bool>,_>("active")?.or(Some(true))})).collect()
    }
    async fn save_reward(
        &self,
        b: i64,
        actor: i64,
        f: domain::Reward,
    ) -> sqlx::Result<Option<i64>> {
        let stock = f.stock.map(|v| v as i32);
        let cost = f.points_cost as i32;
        let active = f.active.unwrap_or(true);
        if f.id == 0 {
            let r=sqlx::query("INSERT INTO crm_loyalty_rewards(owner_id,business_id,name,description,category,points_cost,stock,icon,active) VALUES(?,?,?,?,?,?,?,?,?)").bind(actor).bind(b).bind(f.name).bind(f.description).bind(f.category).bind(cost).bind(stock).bind(f.icon).bind(active).execute(&self.0).await?;
            return Ok(Some(
                r.last_insert_id()
                    .try_into()
                    .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
            ));
        }
        let r=sqlx::query("UPDATE crm_loyalty_rewards SET name=?,description=?,category=?,points_cost=?,stock=?,icon=?,active=? WHERE business_id=? AND id=? AND NOT(BINARY name<=>? AND BINARY description<=>? AND BINARY category<=>? AND points_cost<=>? AND stock<=>? AND BINARY icon<=>? AND active<=>?)")
            .bind(&f.name).bind(&f.description).bind(&f.category).bind(cost).bind(stock).bind(&f.icon).bind(active).bind(b).bind(f.id)
            .bind(&f.name).bind(&f.description).bind(&f.category).bind(cost).bind(stock).bind(&f.icon).bind(active).execute(&self.0).await?;
        Ok((r.rows_affected() > 0).then_some(f.id))
    }
    async fn tiers(
        &self,
        b: i64,
        page: Option<(i64, i64)>,
    ) -> sqlx::Result<(Vec<crate::loyalty::LoyaltyTier>, i64)> {
        loyalty::tiers(&self.0, b, page).await
    }
    async fn save_tier(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        f: crate::loyalty::CreateLoyaltyTierRequest,
    ) -> Result<i64, domain::TierError> {
        loyalty::save_tier(&self.0, b, actor, id, f).await
    }
    async fn remove_tier(&self, b: i64, id: i64) -> Result<(), domain::TierError> {
        loyalty::remove_tier(&self.0, b, id).await
    }
    async fn set_config(
        &self,
        b: i64,
        actor: i64,
        f: crate::loyalty::UpdateLoyaltyConfigRequest,
    ) -> sqlx::Result<()> {
        loyalty::set_config(&self.0, b, actor, f).await
    }
    async fn config(&self, b: i64) -> sqlx::Result<crate::loyalty::LoyaltyConfig> {
        loyalty::config(&self.0, b).await
    }
    async fn points(
        &self,
        b: i64,
        actor: i64,
        input: &domain::Points,
        redeem: bool,
        cfg: &crate::loyalty::LoyaltyConfig,
    ) -> Result<(), domain::PointsError> {
        loyalty::apply(&self.0, b, actor, input, redeem, cfg).await
    }
    async fn visit(&self, b: i64, actor: i64, id: i64, amount: f64) -> sqlx::Result<()> {
        loyalty::visit(&self.0, b, actor, id, amount).await
    }
    async fn email_exists(&self, b: i64, email: &str) -> sqlx::Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM crm_customers WHERE business_id=? AND email=?)",
        )
        .bind(b)
        .bind(email)
        .fetch_one(&self.0)
        .await
    }
    async fn merge(&self, b: i64, actor: i64, primary: i64, secondary: i64) -> sqlx::Result<()> {
        if primary == secondary {
            return Err(sqlx::Error::Protocol("customer ids must differ".into()));
        }
        let mut tx = self.0.begin().await?;
        let mut points = 0i64;
        let mut visits = 0i64;
        let mut spent = 0.0;
        for id in [primary.min(secondary), primary.max(secondary)] {
            let (p,v,s)=sqlx::query_as::<_,(Option<i64>,Option<i64>,Option<f64>)>("SELECT loyalty_points,visit_count,CAST(total_spent AS DOUBLE) FROM crm_customers WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(id).fetch_one(&mut *tx).await?;
            points += p.unwrap_or_default();
            visits += v.unwrap_or_default();
            spent += s.unwrap_or_default();
        }
        let max = i64::from(i32::MAX);
        sqlx::query("UPDATE crm_customers SET loyalty_points=?,visit_count=?,total_spent=? WHERE business_id=? AND id=?").bind(points.min(max)).bind(visits.min(max)).bind(format!("{spent:.2}")).bind(b).bind(primary).execute(&mut *tx).await?;
        for table in PURGE.iter().chain(DETACH) {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {table} SET customer_id=? WHERE business_id=? AND customer_id=?"
            )))
            .bind(primary)
            .bind(b)
            .bind(secondary)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM crm_customers WHERE business_id=? AND id=?")
            .bind(b)
            .bind(secondary)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        loyalty::note(
            &self.0,
            b,
            actor,
            primary,
            "note",
            &format!("Merged customer #{secondary} into this profile"),
            serde_json::json!({"merged_customer_id":secondary}),
        )
        .await;
        Ok(())
    }
    async fn transactions(
        &self,
        b: i64,
        id: i64,
        page: i64,
        page_size: i64,
    ) -> sqlx::Result<crate::loyalty::ListLoyaltyTransactionsResponse> {
        use crate::loyalty::{ListLoyaltyTransactionsResponse, LoyaltyTransaction};
        // Zero lists every customer. The filter is left out rather than made
        // conditional so MySQL can use the customer index.
        let filter = if id == 0 { "" } else { " AND customer_id=?" };
        let count =
            format!("SELECT COUNT(*) FROM crm_loyalty_transactions WHERE business_id=?{filter}");
        let page_sql = format!("SELECT id,owner_id,customer_id,type,points,balance_before,balance_after,COALESCE(description,'') description,reference_id,COALESCE(reference_type,'') reference_type,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') stamp FROM crm_loyalty_transactions WHERE business_id=?{filter} ORDER BY created_at DESC,id DESC LIMIT ? OFFSET ?");
        let mut count = sqlx::query_scalar(sqlx::AssertSqlSafe(count.as_str())).bind(b);
        let mut rows = sqlx::query(sqlx::AssertSqlSafe(page_sql.as_str())).bind(b);
        if id != 0 {
            count = count.bind(id);
            rows = rows.bind(id);
        }
        let (total, rows) = tokio::try_join!(
            count.fetch_one(&self.0),
            rows.bind(page_size)
                .bind((page - 1) * page_size)
                .fetch_all(&self.0)
        )?;
        let transactions = rows
            .into_iter()
            .map(|r| {
                Ok(LoyaltyTransaction {
                    id: r.try_get("id")?,
                    owner_id: r.try_get("owner_id")?,
                    customer_id: r.try_get("customer_id")?,
                    r#type: r.try_get("type")?,
                    points: r.try_get("points")?,
                    balance_before: r.try_get("balance_before")?,
                    balance_after: r.try_get("balance_after")?,
                    description: r.try_get("description")?,
                    reference_id: r.try_get("reference_id")?,
                    reference_type: r.try_get("reference_type")?,
                    created_at: r.try_get("stamp")?,
                })
            })
            .collect::<sqlx::Result<_>>()?;
        Ok(ListLoyaltyTransactionsResponse {
            transactions,
            total,
            page,
            page_size,
        })
    }
    async fn timeline(
        &self,
        b: i64,
        id: i64,
        cursor: Option<domain::Cursor>,
        limit: i32,
    ) -> sqlx::Result<domain::Timeline> {
        let at = cursor.map(|c| c.0);
        let mut rows=sqlx::query("SELECT id,type,description,metadata,CAST(created_at AS DATETIME) stamp FROM crm_customer_timeline WHERE business_id=? AND customer_id=? AND (? IS NULL OR created_at<? OR (created_at=? AND id<?)) ORDER BY created_at DESC,id DESC LIMIT ?")
            .bind(b).bind(id).bind(at).bind(at).bind(at).bind(cursor.map(|c|c.1)).bind(limit+1).fetch_all(&self.0).await?;
        let more = rows.len() > limit as usize;
        if more {
            rows.pop();
        }
        let mut entries = Vec::with_capacity(rows.len());
        let mut next_cursor = None;
        for row in rows {
            let stamp = row
                .try_get::<Option<chrono::NaiveDateTime>, _>("stamp")?
                .unwrap_or_else(|| {
                    chrono::NaiveDate::from_ymd_opt(1, 1, 1)
                        .unwrap()
                        .and_time(chrono::NaiveTime::MIN)
                });
            let entry_id: i64 = row.try_get("id")?;
            if more && entries.len() + 1 == limit as usize {
                let nanos = stamp.and_utc().timestamp().wrapping_mul(1_000_000_000);
                next_cursor = Some(format!("{nanos}:{entry_id}"));
            }
            entries.push(domain::Entry {
                id: entry_id,
                customer_id: id,
                r#type: row.try_get("type")?,
                description: row
                    .try_get::<Option<String>, _>("description")?
                    .unwrap_or_default(),
                metadata: row
                    .try_get::<Option<serde_json::Value>, _>("metadata")?
                    .unwrap_or_else(|| serde_json::json!({})),
                created_at: stamp.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            });
        }
        Ok(domain::Timeline {
            entries,
            next_cursor,
        })
    }
    async fn create(
        &self,
        b: i64,
        actor: i64,
        f: CreateCustomerRequest,
        tags_present: bool,
        consent_present: bool,
    ) -> sqlx::Result<i64> {
        let result=sqlx::query("INSERT INTO crm_customers(owner_id,business_id,first_name,last_name,email,phone,date_of_birth,gender,address,city,country,tags,notes,consent,loyalty_tier,is_active) VALUES(?,?,?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),?,NULLIF(?,''),?,'bronze',TRUE)")
            .bind(actor).bind(b).bind(f.first_name).bind(f.last_name).bind(f.email).bind(f.phone).bind(f.date_of_birth).bind(f.gender).bind(f.address).bind(f.city).bind(f.country)
            .bind(sqlx::types::Json(tags_present.then_some(f.tags))).bind(f.notes).bind(consent_present.then_some(sqlx::types::Json(f.consent))).execute(&self.0).await?;
        i64::try_from(result.last_insert_id()).map_err(|e| sqlx::Error::Decode(Box::new(e)))
    }
    async fn create_many(
        &self,
        b: i64,
        actor: i64,
        rows: &[(CreateCustomerRequest, bool)],
        skip_known: bool,
    ) -> sqlx::Result<usize> {
        let mut known = HashSet::new();
        let emails: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, (f, _))| skip_known && !f.email.is_empty())
            .collect();
        if !emails.is_empty() {
            let mut q = QueryBuilder::<MySql>::new("");
            for (n, (position, (f, _))) in emails.into_iter().enumerate() {
                q.push(if n > 0 { " UNION ALL " } else { "" })
                    .push("SELECT CAST(")
                    .push_bind(position as i64)
                    .push(" AS SIGNED) FROM DUAL WHERE EXISTS(SELECT 1 FROM crm_customers WHERE business_id=")
                    .push_bind(b)
                    .push(" AND email=")
                    .push_bind(&f.email)
                    .push(")");
            }
            known.extend(q.build_query_scalar::<i64>().fetch_all(&self.0).await?);
        }
        let new: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(position, _)| !known.contains(&(*position as i64)))
            .map(|(_, row)| row)
            .collect();
        if new.is_empty() {
            return Ok(0);
        }
        let mut q = QueryBuilder::<MySql>::new("INSERT INTO crm_customers(owner_id,business_id,first_name,last_name,email,phone,date_of_birth,gender,address,city,country,tags,notes,loyalty_tier,is_active) ");
        q.push_values(&new, |mut row, (f, tags)| {
            row.push_bind(actor).push_bind(b).push_bind(&f.first_name);
            for value in [
                &f.last_name,
                &f.email,
                &f.phone,
                &f.date_of_birth,
                &f.gender,
                &f.address,
                &f.city,
                &f.country,
            ] {
                row.push_bind((!value.is_empty()).then_some(value));
            }
            row.push_bind(sqlx::types::Json(tags.then_some(&f.tags)))
                .push_bind((!f.notes.is_empty()).then_some(&f.notes))
                .push("'bronze',TRUE");
        });
        q.build().execute(&self.0).await?;
        Ok(new.len())
    }
    async fn update(&self, b: i64, c: Customer) -> sqlx::Result<bool> {
        let mut tx = self.0.begin().await?;
        let res=sqlx::query("UPDATE crm_customers SET first_name=?,last_name=NULLIF(?,''),email=NULLIF(?,''),phone=NULLIF(?,''),date_of_birth=?,gender=NULLIF(?,''),address=NULLIF(?,''),city=NULLIF(?,''),country=NULLIF(?,''),tags=?,notes=NULLIF(?,''),consent=?,is_active=? WHERE business_id=? AND id=?")
            .bind(c.first_name).bind(c.last_name).bind(c.email).bind(c.phone).bind(c.date_of_birth).bind(c.gender).bind(c.address).bind(c.city).bind(c.country).bind(sqlx::types::Json(c.tags)).bind(c.notes).bind(sqlx::types::Json(c.consent)).bind(c.is_active).bind(b).bind(c.id).execute(&mut *tx).await?;
        if res.rows_affected() == 0 {
            return Ok(false);
        }
        if !c.loyalty_tier.is_empty() {
            sqlx::query("UPDATE crm_customers SET loyalty_points=COALESCE(loyalty_points,0),loyalty_tier=? WHERE business_id=? AND id=?").bind(c.loyalty_tier).bind(b).bind(c.id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(true)
    }
    async fn delete(&self, b: i64, id: i64) -> sqlx::Result<bool> {
        let mut tx = self.0.begin().await?;
        let deleted = sqlx::query("DELETE FROM crm_customers WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() == 0 {
            return Ok(false);
        }
        for table in PURGE {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE business_id=? AND customer_id=?"
            )))
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        for table in DETACH {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {table} SET customer_id=NULL WHERE business_id=? AND customer_id=?"
            )))
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }
    async fn list(
        &self,
        b: i64,
        mut f: ListCustomersRequest,
    ) -> sqlx::Result<ListCustomersResponse> {
        let offset = domain::page(&mut f);
        let mut count = filter(
            "SELECT COUNT(*) FROM crm_customers WHERE business_id=",
            b,
            &f,
        );
        let mut page = filter(COLUMNS, b, &f);
        page.push(" ORDER BY created_at DESC,id DESC LIMIT ")
            .push_bind(f.page_size)
            .push(" OFFSET ")
            .push_bind(offset);
        let (total, rows) = tokio::try_join!(
            count.build_query_scalar().fetch_one(&self.0),
            page.build().fetch_all(&self.0)
        )?;
        let customers = rows.into_iter().map(record).collect::<sqlx::Result<_>>()?;
        Ok(ListCustomersResponse {
            customers,
            total,
            page: f.page,
            page_size: f.page_size,
        })
    }
    async fn get(&self, b: i64, id: i64) -> sqlx::Result<Option<Customer>> {
        sqlx::query(sqlx::AssertSqlSafe(format!("{COLUMNS}? AND id=?")))
            .bind(b)
            .bind(id)
            .fetch_optional(&self.0)
            .await?
            .map(record)
            .transpose()
    }
    async fn dashboard(&self, b: i64) -> sqlx::Result<GetDashboardResponse> {
        let zone = sqlx::query_scalar::<_, Option<String>>(
            "SELECT timezone FROM businesses WHERE id=? AND is_active=TRUE",
        )
        .bind(b)
        .fetch_optional(&self.0)
        .await?
        .flatten()
        .unwrap_or_default();
        let (start, end) = domain::month(chrono::Utc::now(), &zone);
        // Counted separately so that each count can be answered from an index alone.
        let totals = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM crm_customers WHERE business_id=? AND is_active=TRUE),
                (SELECT COUNT(*) FROM crm_customers WHERE business_id=? AND created_at>=? AND created_at<?),
                (SELECT COUNT(*) FROM crm_customers WHERE business_id=? AND is_active=TRUE AND loyalty_points>0)",
        )
        .bind(b)
        .bind(b)
        .bind(start)
        .bind(end)
        .bind(b)
        .fetch_one(&self.0);
        let top_customers=sqlx::query("SELECT id,first_name,last_name,email,CAST(total_spent AS DOUBLE) spent,loyalty_points,loyalty_tier FROM crm_customers WHERE business_id=? AND is_active=TRUE ORDER BY total_spent DESC LIMIT 10").bind(b).fetch_all(&self.0);
        let ((total_customers, new_this_month, active_loyalty_members), top_customers) =
            tokio::try_join!(totals, top_customers)?;
        let top_customers = top_customers.iter().map(top).collect::<sqlx::Result<_>>()?;
        Ok(GetDashboardResponse {
            total_customers,
            new_this_month,
            active_loyalty_members,
            top_customers,
        })
    }
}
