use super::*;
use crate::{
    application::{
        resume::{Change, Gate},
        Repository,
    },
    domain::settlement::{Refund, Reversal},
    infrastructure::SqlOrders,
};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
use sqlx::MySqlPool;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

fn cashier(business: i64, role: &str) -> AuthUser {
    let permissions: Vec<String> = if role == "cashier" {
        ["pos:orders:create", "pos:orders:refund"]
            .map(String::from)
            .into()
    } else {
        vec![]
    };
    AuthUser {
        business_id: business,
        user_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: role == "owner",
            is_admin: role == "admin",
            apps: vec![EffectiveAppAccess {
                app_id: "pos".into(),
                licensed: true,
                has_access: true,
                permission_scopes: permissions
                    .iter()
                    .map(|p| {
                        (
                            p.clone(),
                            vec![Scope {
                                scope_type: "pos_location".into(),
                                id: "1".into(),
                            }],
                        )
                    })
                    .collect(),
                permissions,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn open_session(pool: &MySqlPool, business: i64) -> sqlx::Result<i64> {
    let id = sqlx::query("INSERT INTO pos_sessions(owner_id,business_id,staff_id) VALUES(?,?,?)")
        .bind(business)
        .bind(business)
        .bind(business)
        .execute(pool)
        .await?
        .last_insert_id();
    Ok(i64::try_from(id).unwrap())
}

async fn order(
    pool: &MySqlPool,
    business: i64,
    session: Option<i64>,
    paid: bool,
) -> sqlx::Result<i64> {
    let id=sqlx::query("INSERT INTO pos_orders (owner_id,business_id,session_id,order_number,status,total,payment_status,amount_paid)
        VALUES (?,?,?,UUID(),?,20,?,?)")
        .bind(business).bind(business).bind(session).bind(if paid {"paid"} else {"pending"})
        .bind(if paid {"paid"} else {"unpaid"}).bind(if paid {20} else {0})
        .execute(pool).await?.last_insert_id();
    Ok(i64::try_from(id).unwrap())
}

async fn post(app: Router, user: AuthUser, path: String, body: &'static str) -> StatusCode {
    app.layer(Extension(user))
        .oneshot(Request::post(path).body(Body::from(body)).unwrap())
        .await
        .unwrap()
        .status()
}

fn settlement_app(repo: Arc<SqlOrders>, gate: Arc<Gate>) -> Router {
    let backplane = onion_platform::backplane::Backplane::from_env().unwrap();
    assert!(!backplane.redis_configured());
    router(
        Orders {
            repository: repo,
            backplane: Arc::new(backplane),
        },
        Arc::new(Tenant),
        Arc::new(NoTickets),
        gate,
    )
}

mod marker;
