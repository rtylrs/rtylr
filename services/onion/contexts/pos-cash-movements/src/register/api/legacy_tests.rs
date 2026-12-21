use super::{
    safe_tests::{actor, register},
    *,
};
use onion_platform::authorization::Scope;
use sqlx::mysql::MySqlPoolOptions;

const DROP: &str = "pos:cash:drop";
const PICKUP: &str = "pos:cash:pickup";
const APPROVE: &str = "pos:cash:approve";

fn member(permission: &str, location: &str, view: Option<&str>) -> AuthUser {
    let mut user = actor(1, false, false, view);
    let app = &mut user.effective_access.as_mut().unwrap().apps[0];
    app.permissions.push(permission.into());
    let scopes = if location.is_empty() {
        vec![]
    } else {
        vec![Scope {
            scope_type: "pos_location".into(),
            id: location.into(),
        }]
    };
    app.permission_scopes.insert(permission.into(), scopes);
    user
}

async fn submit(
    service: &Arc<Register>,
    user: AuthUser,
    action: &str,
    branch: i64,
    terminal: i64,
    session: i64,
) -> StatusCode {
    let request = Request::new(axum::body::Body::from(serde_json::json!({
        "branch_id":branch.to_string(), "terminal_id":terminal.to_string(),
        "session_id":session.to_string(), "employee_id":"7", "amount":1.25, "reason":"count_correction"
    }).to_string()));
    let state = State(service.clone());
    let response = match action {
        DROP => drop_cash(state, Extension(user), request).await,
        PICKUP => pickup(state, Extension(user), request).await,
        APPROVE => adjust(state, Extension(user), request).await,
        _ => unreachable!(),
    };
    response.unwrap_or_else(|error| error).status()
}

#[tokio::test]
async fn action_and_view_grants_must_cover_the_submitted_branch() {
    let pool = MySqlPoolOptions::new().connect_lazy_with(Default::default());
    pool.close().await;
    let service = register(pool);
    let actions = [DROP, PICKUP, APPROVE];
    for permission in actions {
        for other in actions.into_iter().filter(|&action| action != permission) {
            let user = member(permission, "2", Some("2"));
            assert_eq!(
                submit(&service, user, other, 2, 12, 22).await,
                StatusCode::FORBIDDEN,
                "{permission} must not authorize {other}"
            );
        }
        for user in [
            member(permission, "2", Some("3")),
            actor(1, false, false, Some("3")),
        ] {
            assert_eq!(
                submit(&service, user, permission, 3, 13, 23).await,
                StatusCode::FORBIDDEN
            );
        }
    }
    for view in [None, Some("2")] {
        assert_eq!(
            submit(&service, member(APPROVE, "3", view), APPROVE, 3, 13, 23).await,
            StatusCode::FORBIDDEN
        );
    }
}

async fn migrated_pool() -> sqlx::Result<sqlx::MySqlPool> {
    MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(conn, include_str!("legacy_fixtures.sql")).await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn legacy_actions_recheck_access_and_preserve_session_and_terminal_checks() -> sqlx::Result<()>
{
    let pool = migrated_pool().await?;
    let service = register(pool.clone());
    for permission in [DROP, PICKUP, APPROVE] {
        let user = member(permission, "2", Some("3"));
        assert_eq!(
            submit(&service, user, permission, 3, 13, 23).await,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        submit(
            &service,
            member(APPROVE, "3", Some("2")),
            APPROVE,
            3,
            13,
            23
        )
        .await,
        StatusCode::FORBIDDEN
    );
    for (action, user) in [
        (DROP, member(DROP, "2", None)),
        (PICKUP, member(PICKUP, "2", None)),
        (APPROVE, member(APPROVE, "", Some("2"))),
        (APPROVE, member(APPROVE, "2", Some(""))),
    ] {
        assert_eq!(
            submit(&service, user, action, 2, 12, 25).await,
            StatusCode::NOT_FOUND
        );
    }
    let owner = actor(1, true, false, None);
    for (branch, terminal, session) in [
        (2, 12, 23),
        (2, 14, 22),
        (2, 12, 24),
        (2, 12, 26),
        (2, 12, 27),
        (4, 14, 24),
    ] {
        assert_eq!(
            submit(&service, owner.clone(), DROP, branch, terminal, session).await,
            StatusCode::NOT_FOUND
        );
    }
    let counts = || {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT (SELECT COUNT(*) FROM pos_cash_movements),(SELECT COUNT(*) FROM pos_outbox)",
        )
        .fetch_one(&pool)
    };
    for (action, user) in [
        (DROP, member(DROP, "2", None)),
        (PICKUP, actor(1, false, true, None)),
        (APPROVE, owner.clone()),
    ] {
        assert_eq!(
            submit(&service, user, action, 2, 13, 22).await,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        submit(&service, actor(2, true, false, None), DROP, 4, 12, 24).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(counts().await?, (0, 0));
    for (permission, user) in [
        (DROP, member(DROP, "2", None)),
        (PICKUP, member(PICKUP, "2", None)),
        (APPROVE, member(APPROVE, "2", Some("2"))),
        (APPROVE, actor(1, false, true, None)),
    ] {
        assert_eq!(
            submit(&service, user, permission, 2, 12, 22).await,
            StatusCode::OK
        );
    }
    assert_eq!(
        submit(&service, owner, DROP, 2, 12, 25).await,
        StatusCode::OK
    );
    assert_eq!(
        submit(&service, actor(2, true, false, None), PICKUP, 4, 14, 24).await,
        StatusCode::OK
    );
    assert_eq!(
        submit(&service, member(DROP, "3", None), DROP, 2, 12, 22).await,
        StatusCode::FORBIDDEN
    );
    let wide = member(APPROVE, "", Some(""));
    assert_eq!(
        submit(&service, wide, APPROVE, 2, 12, 25).await,
        StatusCode::OK
    );
    assert_eq!(counts().await?, (7, 7));

    sqlx::query("UPDATE pos_terminals SET branch_id=3 WHERE business_id=1 AND id=12")
        .execute(&pool)
        .await?;
    let cashier = member(DROP, "2", None);
    assert_eq!(
        submit(&service, cashier, DROP, 2, 12, 22).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(counts().await?, (7, 7));
    assert_eq!(
        submit(&service, member(DROP, "3", None), DROP, 3, 12, 23).await,
        StatusCode::OK
    );
    assert_eq!(counts().await?, (8, 8));
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn register_entry_can_sync_and_replay_after_terminal_reassignment() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    let amount = CurrencyAmount(1250);
    let draft = domain::draft(
        Input {
            branch_id: Some(2),
            terminal_id: Some(12),
            session_id: Some(22),
            r#type: Some("drop".into()),
            client_entry_id: Some("offline-drop-01".into()),
            ..Default::default()
        },
        1,
        7,
        onion_pos_orders::application::resume::Actor {
            employee: 7,
            roster: None,
        },
        amount,
        None,
    )
    .unwrap();
    sqlx::query("UPDATE pos_terminals SET branch_id=3 WHERE business_id=1 AND id=12")
        .execute(&pool)
        .await?;
    let (entry, duplicate) = infrastructure::record(&pool, draft.clone(), amount, None)
        .await
        .unwrap();
    assert!(!duplicate);
    let (replayed, duplicate) = infrastructure::record(&pool, draft, amount, None)
        .await
        .unwrap();
    assert!(duplicate);
    assert_eq!(entry.id, replayed.id);
    Ok(())
}
