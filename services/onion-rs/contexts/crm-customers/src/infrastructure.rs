use crate::{application::Repository, customer::*, dashboard::*, domain};
use onion_platform::search::prefix;
use sqlx::{mysql::MySqlRow, MySql, MySqlPool, QueryBuilder, Row};

pub struct SqlCustomers(pub MySqlPool);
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
fn filter<'a>(base: &str, b: i64, f: &'a ListCustomersRequest) -> QueryBuilder<'a, MySql> {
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
#[async_trait::async_trait]
impl Repository for SqlCustomers {
    async fn list(
        &self,
        b: i64,
        mut f: ListCustomersRequest,
    ) -> sqlx::Result<ListCustomersResponse> {
        let offset = domain::page(&mut f);
        let total = filter(
            "SELECT COUNT(*) FROM crm_customers WHERE business_id=",
            b,
            &f,
        )
        .build_query_scalar()
        .fetch_one(&self.0)
        .await?;
        let customers = filter(COLUMNS, b, &f)
            .push(" ORDER BY created_at DESC LIMIT ")
            .push_bind(f.page_size)
            .push(" OFFSET ")
            .push_bind(offset)
            .build()
            .fetch_all(&self.0)
            .await?
            .into_iter()
            .map(record)
            .collect::<sqlx::Result<_>>()?;
        Ok(ListCustomersResponse {
            customers,
            total,
            page: f.page,
            page_size: f.page_size,
        })
    }
    async fn get(&self, b: i64, id: i64) -> sqlx::Result<Option<Customer>> {
        sqlx::query(&format!("{COLUMNS}? AND id=?"))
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
        let (total_customers,new_this_month,active_loyalty_members)=sqlx::query_as("SELECT COUNT(IF(is_active=TRUE,1,NULL)),COUNT(IF(created_at>=? AND created_at<?,1,NULL)),COUNT(IF(is_active=TRUE AND loyalty_points>0,1,NULL)) FROM crm_customers WHERE business_id=?").bind(start).bind(end).bind(b).fetch_one(&self.0).await?;
        let top_customers=sqlx::query("SELECT id,first_name,last_name,email,CAST(total_spent AS DOUBLE) spent,loyalty_points,loyalty_tier FROM crm_customers WHERE business_id=? AND is_active=TRUE ORDER BY total_spent DESC LIMIT 10").bind(b).fetch_all(&self.0).await?.iter().map(top).collect::<sqlx::Result<_>>()?;
        Ok(GetDashboardResponse {
            total_customers,
            new_this_month,
            active_loyalty_members,
            top_customers,
        })
    }
}
