use crate::domain::{
    receipt_suffix, ListOrdersRequest, ListOrdersResponse, Order, OrderError, OrderItem,
};
use sqlx::{mysql::MySqlRow, MySql, MySqlPool, QueryBuilder, Row};
use std::collections::HashMap;

const SELECT:&str="SELECT id,owner_id,session_id,table_id,location_id,order_number,type,status,customer_id,customer_name,staff_id,
    CAST(subtotal AS CHAR) subtotal,CAST(discount_amount AS CHAR) discount_amount,CAST(tax_amount AS CHAR) tax_amount,
    CAST(total AS CHAR) total,payment_method,payment_status,CAST(amount_paid AS CHAR) amount_paid,CAST(change_due AS CHAR) change_due,
    notes,kitchen_notes,CAST(created_at AS DATETIME) AS created_at,CAST(updated_at AS DATETIME) AS updated_at,CAST(paid_at AS DATETIME) AS paid_at,
    (SELECT d.driver_user_id FROM pos_order_drivers d WHERE d.business_id=o.business_id AND d.order_id=o.id) AS driver_user_id,
    (SELECT u.name FROM pos_order_drivers d JOIN pos_users u ON u.business_id=d.business_id AND u.user_id=d.driver_user_id
        AND u.location_id=COALESCE(NULLIF(o.location_id,0),o.branch_id,0) WHERE d.business_id=o.business_id AND d.order_id=o.id) AS driver_name
    FROM pos_orders o WHERE business_id=";

fn text(row: &MySqlRow, key: &str) -> sqlx::Result<String> {
    row.try_get::<Option<String>, _>(key)
        .map(Option::unwrap_or_default)
}
fn id(row: &MySqlRow, key: &str) -> sqlx::Result<i64> {
    row.try_get::<Option<i64>, _>(key)
        .map(Option::unwrap_or_default)
}
fn decimal(row: &MySqlRow, key: &str) -> sqlx::Result<f64> {
    Ok(text(row, key)?.parse().unwrap_or_default())
}
fn time(row: &MySqlRow, key: &str) -> sqlx::Result<String> {
    Ok(row
        .try_get::<Option<chrono::NaiveDateTime>, _>(key)?
        .map(|t| onion_platform::booking_outbox::format_rfc3339_nano(t.and_utc()))
        .unwrap_or_default())
}
fn order(r: MySqlRow) -> sqlx::Result<Order> {
    Ok(Order {
        id: r.try_get("id")?,
        owner_id: r.try_get("owner_id")?,
        session_id: id(&r, "session_id")?,
        table_id: id(&r, "table_id")?,
        location_id: id(&r, "location_id")?,
        order_number: r.try_get("order_number")?,
        r#type: text(&r, "type")?,
        status: text(&r, "status")?,
        customer_id: id(&r, "customer_id")?,
        customer_name: text(&r, "customer_name")?,
        staff_id: id(&r, "staff_id")?,
        subtotal: decimal(&r, "subtotal")?,
        discount_amount: decimal(&r, "discount_amount")?,
        tax_amount: decimal(&r, "tax_amount")?,
        total: decimal(&r, "total")?,
        payment_method: text(&r, "payment_method")?,
        payment_status: text(&r, "payment_status")?,
        amount_paid: decimal(&r, "amount_paid")?,
        change_due: decimal(&r, "change_due")?,
        notes: text(&r, "notes")?,
        kitchen_notes: text(&r, "kitchen_notes")?,
        created_at: time(&r, "created_at")?,
        updated_at: time(&r, "updated_at")?,
        paid_at: time(&r, "paid_at")?,
        items: Vec::new(),
        driver_user_id: r.try_get("driver_user_id")?,
        driver_name: r.try_get("driver_name")?,
        cash_paid: None,
        cash_refunded: None,
        refunded: None,
    })
}
async fn items(pool: &MySqlPool, business: i64, orders: &mut [Order]) -> sqlx::Result<()> {
    if orders.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = orders.iter().map(|o| o.id).collect();
    let mut by_order = lines(pool, business, &ids, true).await?;
    for o in orders {
        o.items = by_order.remove(&o.id).unwrap_or_default();
    }
    Ok(())
}
async fn lines(
    pool: &MySqlPool,
    business: i64,
    orders: &[i64],
    list: bool,
) -> sqlx::Result<HashMap<i64, Vec<OrderItem>>> {
    let mut sql=QueryBuilder::<MySql>::new("SELECT i.id,i.order_id,i.menu_item_id,i.name,i.sku,CAST(i.quantity AS CHAR) quantity,CAST(i.unit_price AS CHAR) unit_price,
        CAST(i.discount_pct AS CHAR) discount_pct,CAST(i.discount_amount AS CHAR) discount_amount,CAST(i.tax_rate AS CHAR) tax_rate,CAST(i.total AS CHAR) total,
        i.notes,i.status,CAST(i.created_at AS DATETIME) AS created_at FROM pos_order_items i JOIN pos_orders o ON o.id=i.order_id WHERE o.business_id=");
    sql.push_bind(business).push(" AND i.order_id IN (");
    let mut ids = sql.separated(",");
    for id in orders {
        ids.push_bind(*id);
    }
    sql.push(")");
    if list {
        sql.push(" ORDER BY i.created_at,i.id");
    }
    let mut by_order: HashMap<i64, Vec<OrderItem>> = HashMap::new();
    for r in sql.build().fetch_all(pool).await? {
        let order_id = r.try_get("order_id")?;
        let item = OrderItem {
            id: r.try_get("id")?,
            order_id,
            menu_item_id: id(&r, "menu_item_id")?,
            name: r.try_get("name")?,
            sku: text(&r, "sku")?,
            quantity: decimal(&r, "quantity")?,
            unit_price: decimal(&r, "unit_price")?,
            discount_pct: decimal(&r, "discount_pct")?,
            discount_amount: decimal(&r, "discount_amount")?,
            tax_rate: decimal(&r, "tax_rate")?,
            total: decimal(&r, "total")?,
            notes: text(&r, "notes")?,
            status: r
                .try_get::<Option<String>, _>("status")?
                .unwrap_or_else(|| {
                    if list {
                        "pending".into()
                    } else {
                        String::new()
                    }
                }),
            created_at: time(&r, "created_at")?,
        };
        by_order.entry(order_id).or_default().push(item);
    }
    Ok(by_order)
}

pub(super) async fn detail(pool: &MySqlPool, business: i64, id: i64) -> Result<Order, OrderError> {
    let query = format!("{SELECT}? AND id=?");
    let record = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
        .bind(business)
        .bind(id)
        .try_map(order)
        .fetch_optional(pool);
    let ids = [id];
    let (record, mut items, cash) = tokio::try_join!(
        record,
        lines(pool, business, &ids, false),
        super::refund_cash::order_cash(pool, business, id)
    )
    .map_err(|_| OrderError::Internal)?;
    let mut record = record.ok_or(OrderError::Missing)?;
    record.items = items.remove(&id).unwrap_or_default();
    if let Some(cash) = cash {
        record.cash_paid = Some(cash.paid as f64 / 100.0);
        record.cash_refunded = Some(cash.refunded as f64 / 100.0);
        record.refunded = Some(cash.returned as f64 / 100.0);
    }
    Ok(record)
}

fn filtered<'a>(prefix: &str, business: i64, q: &'a ListOrdersRequest) -> QueryBuilder<MySql> {
    let mut sql = QueryBuilder::new(prefix);
    sql.push_bind(business);
    if let Some(session) = q.session_id.filter(|v| *v > 0) {
        sql.push(" AND session_id=").push_bind(session);
    }
    let statuses: Vec<_> = q
        .status
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if !statuses.is_empty() {
        sql.push(" AND status IN (");
        let mut parts = sql.separated(",");
        for s in statuses {
            parts.push_bind(s);
        }
        sql.push(")");
    }
    if !q.date_from.is_empty() {
        sql.push(" AND created_at>=").push_bind(&q.date_from);
    }
    if !q.date_to.is_empty() {
        sql.push(" AND created_at<DATE_ADD(")
            .push_bind(&q.date_to)
            .push(",INTERVAL 1 DAY)");
    }
    let search = q.search.trim();
    if !search.is_empty() {
        sql.push(" AND (order_number=").push_bind(search);
        let terms = search
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(|s| format!("+{s}*"))
            .collect::<Vec<_>>()
            .join(" ");
        if !terms.is_empty() {
            sql.push(" OR MATCH(o.order_number,o.customer_name,o.customer_phone) AGAINST (")
                .push_bind(terms)
                .push(" IN BOOLEAN MODE)");
        }
        if let Some(suffix) = receipt_suffix(search) {
            sql.push(" OR order_number LIKE ")
                .push_bind(format!("%-{suffix}"));
        }
        sql.push(")");
    }
    sql
}

pub(super) async fn list(
    pool: &MySqlPool,
    business: i64,
    q: &ListOrdersRequest,
) -> sqlx::Result<ListOrdersResponse> {
    let page = q.page.max(1);
    let page_size = if q.page_size < 1 {
        50
    } else {
        q.page_size.min(200)
    };
    let offset = (page - 1).saturating_mul(page_size).min(10000);
    let mut sql = filtered(SELECT, business, q);
    // Unqualified, this would sort by the cast alias and miss the index.
    sql.push(" ORDER BY o.created_at DESC,o.id DESC LIMIT ")
        .push_bind(page_size + 1)
        .push(" OFFSET ")
        .push_bind(offset);
    let mut count = filtered(
        "SELECT COUNT(*) FROM pos_orders o WHERE business_id=",
        business,
        q,
    );
    let mut has_more = false;
    let rows = async {
        let mut orders = sql.build().try_map(order).fetch_all(pool).await?;
        has_more = orders.len() > page_size as usize;
        orders.truncate(page_size as usize);
        items(pool, business, &mut orders).await?;
        Ok(orders)
    };
    let (orders, total) = tokio::try_join!(rows, count.build_query_scalar().fetch_one(pool))?;
    Ok(ListOrdersResponse {
        orders,
        total,
        has_more,
        page,
        page_size,
    })
}
pub(super) async fn held(pool: &MySqlPool, business: i64) -> sqlx::Result<Vec<Order>> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SELECT}? AND status='held' ORDER BY o.created_at DESC LIMIT 200"
    )))
    .bind(business)
    .try_map(order)
    .fetch_all(pool)
    .await
}
