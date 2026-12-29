use super::{
    safe_tests::{actor, register},
    *,
};
use onion_platform::authorization::Scope;
use sqlx::mysql::MySqlPoolOptions;

mod links;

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
        // The user is the manager behind the PIN, at a till signed in with
        // an account that may not approve anything.
        APPROVE => {
            let s = links::service(&service.ledger.0, user);
            let staff = [(2, 19), (3, 21), (4, 20)];
            let (_, staff) = staff.into_iter().find(|(id, _)| *id == branch).unwrap();
            let token = s.gate.issue(1, branch, 9, staff, 7).unwrap().0;
            let till = member("pos:orders:view", &branch.to_string(), None);
            adjust(State(s), Extension(till), pinned(request, &token)).await
        }
        _ => unreachable!(),
    };
    response.unwrap_or_else(|error| error).status()
}

fn pinned(mut request: Request, token: &str) -> Request {
    request
        .headers_mut()
        .insert(onion_platform::posoperator::HEADER, token.parse().unwrap());
    request
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_adjustment_needs_a_managers_pin_and_is_recorded_under_them() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    links::manager_roster(&pool).await?;
    let body = || {
        Request::new(axum::body::Body::from(
            serde_json::json!({
                "branch_id":"2", "terminal_id":"12", "session_id":"22",
                "employee_id":"7", "amount":1.25, "reason":"count_correction"
            })
            .to_string(),
        ))
    };
    let send = |s: Arc<Register>, till: AuthUser, request: Request| async move {
        let answer = adjust(State(s), Extension(till), request).await;
        answer.unwrap_or_else(|error| error).status()
    };
    let manager = || links::service(&pool, member(APPROVE, "2", Some("2")));
    let token = |s: &Register, person, staff| s.gate.issue(1, 2, person, staff, 7).unwrap().0;
    let till = member("pos:orders:view", "2", None);

    // Not even an owner's till adjusts without a PIN.
    for account in [
        till.clone(),
        member(APPROVE, "2", Some("2")),
        actor(1, true, false, None),
    ] {
        assert_eq!(
            send(manager(), account, body()).await,
            StatusCode::BAD_REQUEST
        );
    }
    let cashier = links::service(&pool, member(DROP, "2", Some("2")));
    let pin = token(&cashier, 9, 19);
    assert_eq!(
        send(cashier, till.clone(), pinned(body(), &pin)).await,
        StatusCode::FORBIDDEN
    );
    // A PIN of another location, a person off the staff list, a foreign till.
    let s = manager();
    let elsewhere = s.gate.issue(1, 3, 9, 21, 7).unwrap().0;
    let gone = token(&s, 9, 99);
    let good = token(&s, 9, 19);
    for (account, pin) in [
        (till.clone(), &elsewhere),
        (till.clone(), &gone),
        (member("pos:orders:view", "3", None), &good),
        (actor(2, true, false, None), &good),
    ] {
        assert_eq!(
            send(s.clone(), account, pinned(body(), pin)).await,
            StatusCode::FORBIDDEN
        );
    }
    // Taken off the location in Team during the shift, with the same PIN.
    let team = "FROM pos_member_locations WHERE business_id=1 AND user_id=9 AND location_id=2";
    sqlx::query(sqlx::AssertSqlSafe(format!("DELETE {team}")))
        .execute(&pool)
        .await?;
    let roaming = links::service(&pool, member(APPROVE, "", Some("")));
    // Managing staff everywhere lets a person approve everywhere, but
    // managing staff at this location does not replace the assignment.
    let staff_manager = |location: &str| {
        let mut user = member(APPROVE, "2", Some("2"));
        let app = &mut user.effective_access.as_mut().unwrap().apps[0];
        let other = member("pos:employees:manage", location, None);
        let other = &other.effective_access.as_ref().unwrap().apps[0];
        let key = "pos:employees:manage".to_owned();
        app.permission_scopes
            .insert(key.clone(), other.permission_scopes[&key].clone());
        app.permissions.push(key);
        links::service(&pool, user)
    };
    for s in [s.clone(), roaming, staff_manager("2")] {
        assert_eq!(
            send(s, till.clone(), pinned(body(), &good)).await,
            StatusCode::FORBIDDEN
        );
    }
    let recorded = "SELECT COUNT(*) FROM pos_cash_movements";
    let none: i64 = sqlx::query_scalar(recorded).fetch_one(&pool).await?;
    assert_eq!(none, 0);
    let everywhere = send(staff_manager(""), till.clone(), pinned(body(), &good));
    assert_eq!(everywhere.await, StatusCode::OK);
    sqlx::query("DELETE FROM pos_cash_movements")
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES (1,9,2)")
        .execute(&pool)
        .await?;

    assert_eq!(send(s, till, pinned(body(), &good)).await, StatusCode::OK);
    let entry: (i64, i64, Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT employee_id,recorded_by_user_id,pos_user_id,approved_by FROM pos_cash_movements",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(entry, (9, 7, Some(19), Some(9)));
    Ok(())
}

type AdjustmentLine = (
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    i64,
    Option<i64>,
    Option<i64>,
    String,
    serde_json::Value,
);

fn adjustment(branch: i64, terminal: i64, session: i64) -> Request {
    Request::new(axum::body::Body::from(
        serde_json::json!({
            "branch_id":branch.to_string(), "terminal_id":terminal.to_string(),
            "session_id":session.to_string(), "employee_id":"7", "amount":1.25,
            "reason":"count_correction"
        })
        .to_string(),
    ))
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_adjustment_has_one_history_line_that_names_its_approver() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    links::manager_roster(&pool).await?;
    let send = |s: Arc<Register>, till: AuthUser, request: Request| async move {
        let answer = adjust(State(s), Extension(till), request).await;
        answer.unwrap_or_else(|error| error).status()
    };
    let lines = || {
        sqlx::query_as::<_, AdjustmentLine>(
            "SELECT business_id,branch_id,terminal_id,session_id,employee_id,pos_user_id,
                    recorded_by_user_id,reason,after_state
             FROM pos_audit_log WHERE action='register.entry.recorded' AND entity_type='register_entry'
             ORDER BY id",
        )
        .fetch_all(&pool)
    };
    let north = links::service(&pool, member(APPROVE, "2", Some("2")));
    let pin = north.gate.issue(1, 2, 9, 19, 7).unwrap().0;
    let till = member("pos:orders:view", "2", None);

    // Refused: no PIN, and a manager without cash approval.
    let cashier = links::service(&pool, member(DROP, "2", Some("2")));
    let theirs = cashier.gate.issue(1, 2, 9, 19, 7).unwrap().0;
    for (s, request, status) in [
        (
            north.clone(),
            adjustment(2, 12, 22),
            StatusCode::BAD_REQUEST,
        ),
        (
            cashier,
            pinned(adjustment(2, 12, 22), &theirs),
            StatusCode::FORBIDDEN,
        ),
    ] {
        assert_eq!(send(s, till.clone(), request).await, status);
    }
    assert!(lines().await?.is_empty());

    let answer = send(
        north.clone(),
        till.clone(),
        pinned(adjustment(2, 12, 22), &pin),
    );
    assert_eq!(answer.await, StatusCode::OK);
    let mut manager = member(APPROVE, "4", Some("4"));
    manager.business_id = 2;
    let south = links::service(&pool, manager);
    let south_pin = south.gate.issue(2, 4, 9, 20, 7).unwrap().0;
    let mut south_till = member("pos:orders:view", "4", None);
    south_till.business_id = 2;
    let answer = send(south, south_till, pinned(adjustment(4, 14, 24), &south_pin));
    assert_eq!(answer.await, StatusCode::OK);

    let written = lines().await?;
    let expected = [
        (1, 2, Some(12), Some(22), 9, Some(19), Some(7), "Supervisor"),
        (2, 4, Some(14), Some(24), 9, Some(20), Some(7), "South"),
    ];
    assert_eq!(written.len(), expected.len());
    for (line, (business, branch, terminal, session, who, roster, account, name)) in
        written.into_iter().zip(expected)
    {
        let (b, l, t, s, employee, pos_user, recorder, reason, state) = line;
        assert_eq!(
            (b, l, t, s, employee, pos_user, recorder),
            (business, branch, terminal, session, who, roster, account)
        );
        assert_eq!(reason, "count_correction");
        assert_eq!(state["approved_by"], name);
        assert_eq!(state["type"], "cash_in");
        assert_eq!(state["amount"], "1.25");
        assert_eq!(state["currency"], "USD");
    }

    // Sent again under the same key, it is the same adjustment.
    for _ in 0..2 {
        let input = Input {
            branch_id: Some(2),
            terminal_id: Some(12),
            session_id: Some(22),
            client_entry_id: Some("adjust-key-1".into()),
            r#type: Some("cash_in".into()),
            reason: Some("count_correction".into()),
            ..Default::default()
        };
        let acting = application::Acting {
            business: 1,
            actor: Actor {
                employee: 9,
                roster: Some(19),
            },
            approved_by: Some(9),
            policy: application::SessionLocation::Optional,
        };
        let recorded = north.legacy(7, input, CurrencyAmount(2000), acting).await;
        assert!(recorded.is_ok());
    }
    assert_eq!(lines().await?.len(), 3);

    // Without its line, the adjustment is not recorded either.
    let count = "SELECT COUNT(*) FROM pos_cash_movements";
    let before: i64 = sqlx::query_scalar(count).fetch_one(&pool).await?;
    assert_eq!(before, 3);
    sqlx::query("ALTER TABLE pos_audit_log DROP COLUMN action")
        .execute(&pool)
        .await?;
    let answer = send(north, till, pinned(adjustment(2, 12, 22), &pin));
    assert_eq!(answer.await, StatusCode::INTERNAL_SERVER_ERROR);
    let after: i64 = sqlx::query_scalar(count).fetch_one(&pool).await?;
    assert_eq!(after, before);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_adjustment_of_ones_own_drawer_needs_someone_else() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    links::manager_roster(&pool).await?;
    // Session 26 is the drawer that account 9, the manager's own, opened.
    sqlx::query("UPDATE pos_sessions SET staff_id=9 WHERE business_id=1 AND id=26")
        .execute(&pool)
        .await?;
    let till = |account: i64| {
        let mut user = member("pos:orders:view", "2", None);
        user.user_id = account;
        user
    };
    for manager in [
        member(APPROVE, "2", Some("2")),
        actor(1, true, false, Some("")),
        actor(1, false, true, Some("")),
    ] {
        let s = links::service(&pool, manager);
        let send = |account: i64, session: i64| {
            let pin = s.gate.issue(1, 2, 9, 19, account).unwrap().0;
            let request = pinned(adjustment(2, 12, session), &pin);
            adjust(State(s.clone()), Extension(till(account)), request)
        };
        let refused = send(9, 26).await.unwrap_err();
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(refused.into_body(), 65536).await;
        let body: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
        assert_eq!(body["code"], "register_drawer_own");
        for table in ["pos_cash_movements", "pos_audit_log"] {
            let left: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                    .fetch_one(&pool)
                    .await?;
            assert_eq!(left, 0, "{table}");
        }
        // What they approved before does not make the drawer theirs.
        for _ in 0..2 {
            assert_eq!(send(7, 22).await.unwrap().status(), StatusCode::OK);
        }
        for table in ["pos_cash_movements", "pos_audit_log"] {
            sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}")))
                .execute(&pool)
                .await?;
        }
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn whoever_took_part_in_the_shift_by_pin_does_not_adjust_its_drawer() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    links::manager_roster(&pool).await?;
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE fixture LIKE pos_refunds;
         ALTER TABLE fixture RENAME TO pos_refunds;",
    )
    .execute(&pool)
    .await?;
    let entry = |business: i64, session: i64, employee: i64, roster: i64| {
        format!(
            "INSERT INTO pos_cash_movements
                (business_id,branch_id,session_id,employee_id,pos_user_id,recorded_by_user_id,type,amount,currency)
             VALUES ({business},2,{session},{employee},{roster},7,'cash_out',1,'USD')"
        )
    };
    // A refund with its History line.
    let refund = |business: i64, session: i64, employee: i64, roster: i64| {
        format!(
            "INSERT INTO pos_refunds (id,owner_id,business_id,order_id,session_id,amount,refunded_by)
             VALUES (51,{business},{business},41,{session},1,7);
             INSERT INTO pos_audit_log
                (business_id,branch_id,session_id,employee_id,pos_user_id,recorded_by_user_id,action,entity_type,entity_id,history_key)
             VALUES ({business},2,NULL,{employee},{roster},7,'order.refunded','order',41,'order.refunded:41:51')"
        )
    };
    let void = format!(
        "{};
         INSERT INTO pos_cash_movements
            (business_id,branch_id,session_id,employee_id,pos_user_id,recorded_by_user_id,type,amount,currency,void_of_id)
         VALUES (1,2,22,9,19,7,'void',1,'USD',LAST_INSERT_ID())",
        entry(1, 22, 11, 23)
    );
    let signed_in = "INSERT INTO pos_audit_log
            (business_id,branch_id,terminal_id,employee_id,pos_user_id,recorded_by_user_id,action,entity_type,entity_id)
         VALUES (1,2,12,9,19,7,'people.signed_in','pos_user',19)";
    let cases = [
        ("only signed in", signed_in.to_owned(), StatusCode::OK),
        ("an entry", entry(1, 22, 9, 19), StatusCode::FORBIDDEN),
        ("a refund", refund(1, 22, 9, 19), StatusCode::FORBIDDEN),
        ("a colleague's entry", entry(1, 22, 11, 23), StatusCode::OK),
        ("the void of a colleague's entry", void, StatusCode::OK),
        (
            "a colleague's refund",
            refund(1, 22, 11, 23),
            StatusCode::OK,
        ),
        (
            "an entry of an earlier shift",
            entry(1, 27, 9, 19),
            StatusCode::OK,
        ),
        (
            "a refund of an earlier shift",
            refund(1, 27, 9, 19),
            StatusCode::OK,
        ),
        (
            "another business's entry",
            entry(2, 22, 9, 19),
            StatusCode::OK,
        ),
        (
            "another business's refund",
            refund(2, 22, 9, 19),
            StatusCode::OK,
        ),
    ];
    for manager in [
        member(APPROVE, "2", Some("2")),
        actor(1, true, false, Some("")),
    ] {
        let s = links::service(&pool, manager);
        let pin = s.gate.issue(1, 2, 9, 19, 7).unwrap().0;
        for (name, sql, status) in &cases {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
                .execute(&pool)
                .await?;
            let till = member("pos:orders:view", "2", None);
            let request = pinned(adjustment(2, 12, 22), &pin);
            let answer = adjust(State(s.clone()), Extension(till), request).await;
            let answer = answer.unwrap_or_else(|error| error);
            assert_eq!(answer.status(), *status, "{name}");
            let recorded: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM pos_cash_movements WHERE approved_by IS NOT NULL",
            )
            .fetch_one(&pool)
            .await?;
            assert_eq!(recorded, i64::from(*status == StatusCode::OK), "{name}");
            for table in ["pos_cash_movements", "pos_audit_log", "pos_refunds"] {
                sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}")))
                    .execute(&pool)
                    .await?;
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn action_and_view_grants_must_cover_the_submitted_branch() {
    let pool = MySqlPoolOptions::new().connect_lazy_with(Default::default());
    pool.close().await;
    let service = register(pool);
    for permission in [DROP, PICKUP, APPROVE] {
        for other in [DROP, PICKUP] {
            if other == permission {
                continue;
            }
            let user = member(permission, "2", Some("2"));
            assert_eq!(
                submit(&service, user, other, 2, 12, 22).await,
                StatusCode::FORBIDDEN,
                "{permission} must not authorize {other}"
            );
        }
    }
    for permission in [DROP, PICKUP] {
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
    links::manager_roster(&pool).await?;
    let service = register(pool.clone());
    for permission in [DROP, PICKUP, APPROVE] {
        let user = member(permission, "2", Some("3"));
        assert_eq!(
            submit(&service, user, permission, 3, 13, 23).await,
            StatusCode::FORBIDDEN
        );
    }
    // Approving also needs the cash itself in view, at the same location.
    for user in [
        member(APPROVE, "3", Some("2")),
        member(APPROVE, "3", None),
        member(DROP, "3", Some("3")),
        member(PICKUP, "3", Some("3")),
    ] {
        assert_eq!(
            submit(&service, user, APPROVE, 3, 13, 23).await,
            StatusCode::FORBIDDEN
        );
    }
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
    assert_eq!(
        submit(&service, owner.clone(), DROP, 2, 0, 22).await,
        StatusCode::BAD_REQUEST
    );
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
async fn moved_terminals_allow_only_authorized_replays() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    sqlx::query("UPDATE businesses SET currency='KWD' WHERE id=1")
        .execute(&pool)
        .await?;
    let service = register(pool.clone());
    let cashier = member("pos:register:use", "2", None);
    let counts = || {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT (SELECT COUNT(*) FROM pos_cash_movements),
                    (SELECT COUNT(*) FROM pos_outbox),
                    (SELECT COUNT(*) FROM pos_audit_log
                     WHERE action IN ('register.entry.recorded','register.currency.swapped'))",
        )
        .fetch_one(&pool)
    };
    for swap in [true, false] {
        let user = if swap {
            actor(1, false, true, None)
        } else {
            cashier.clone()
        };
        let first = keyed(&service, user, swap, "committed", Some(12))
            .await
            .unwrap();
        assert_ne!(first["duplicate"], true);
        let amount = if swap {
            &first["swap"]["out_leg"]["amount"]
        } else {
            &first["entry"]["amount"]
        };
        assert_eq!(amount, 1.257);
    }
    assert_eq!(counts().await?, (3, 3, 4));
    sqlx::query("UPDATE pos_terminals SET branch_id=3 WHERE business_id=1 AND id=12")
        .execute(&pool)
        .await?;
    for swap in [true, false] {
        for user in [
            actor(1, false, false, None),
            member("pos:register:use", "3", None),
        ] {
            assert_eq!(
                keyed(&service, user, swap, "committed", Some(12)).await,
                Err(StatusCode::FORBIDDEN)
            );
        }
        let replay = keyed(&service, cashier.clone(), swap, "committed", Some(12))
            .await
            .unwrap();
        assert_eq!(replay["duplicate"], true);
        for terminal in [12, 14, -1] {
            assert_eq!(
                keyed(
                    &service,
                    actor(1, true, false, None),
                    swap,
                    "offline-new",
                    Some(terminal)
                )
                .await,
                Err(StatusCode::NOT_FOUND)
            );
        }
    }
    assert_eq!(counts().await?, (3, 3, 4));
    for swap in [true, false] {
        assert_ne!(
            keyed(&service, cashier.clone(), swap, "no-terminal", None)
                .await
                .unwrap()["duplicate"],
            true
        );
    }
    assert_eq!(counts().await?, (6, 6, 8));
    Ok(())
}

async fn keyed(
    service: &Arc<Register>,
    user: AuthUser,
    swap: bool,
    key: &str,
    terminal: Option<i64>,
) -> Result<serde_json::Value, StatusCode> {
    let mut data = if swap {
        serde_json::json!({"swap_key":key,"out_currency":"KWD","out_amount":1.257,"in_currency":"USD","in_amount":4.10})
    } else {
        serde_json::json!({"client_entry_id":key,"type":"drop","currency":"KWD","amount":1.257})
    };
    data["branch_id"] = "2".into();
    data["session_id"] = "22".into();
    if let Some(id) = terminal {
        data["terminal_id"] = id.to_string().into();
    }
    let request = Request::new(axum::body::Body::from(data.to_string()));
    let state = State(service.clone());
    let response = if swap {
        swap::create(state, Extension(user), request).await
    } else {
        create(state, Extension(user), request).await
    }
    .map_err(|error| error.status())?;
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    Ok(serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
#[ignore = "requires isolated migrated MySQL and performance_schema"]
async fn cash_write_waits_for_terminal_reassignment() -> sqlx::Result<()> {
    use std::time::Duration;
    let pool = migrated_pool().await?;
    sqlx::query("DROP TEMPORARY TABLE pos_terminals")
        .execute(&pool)
        .await?;
    let terminal = sqlx::query(
        "INSERT INTO pos_terminals (business_id,branch_id,name) VALUES (1,2,'Concurrent move')",
    )
    .execute(&pool)
    .await?
    .last_insert_id();
    let service = register(pool.clone());
    let other =
        sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let mut moving = other.begin().await?;
    sqlx::query("UPDATE pos_terminals SET branch_id=3 WHERE business_id=1 AND id=?")
        .bind(terminal)
        .execute(&mut *moving)
        .await?;
    let write = submit(
        &service,
        member(DROP, "2", None),
        DROP,
        2,
        i64::try_from(terminal).unwrap(),
        22,
    );
    tokio::pin!(write);
    let waiting = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let blocked = sqlx::query_scalar::<_, i64>(
                "SELECT 1 FROM performance_schema.data_lock_waits w
                 JOIN performance_schema.threads t ON t.THREAD_ID=w.BLOCKING_THREAD_ID
                 JOIN performance_schema.data_locks l ON l.ENGINE_LOCK_ID=w.REQUESTING_ENGINE_LOCK_ID
                 WHERE t.PROCESSLIST_ID=CONNECTION_ID() AND l.OBJECT_SCHEMA=DATABASE()
                 AND l.OBJECT_NAME='pos_terminals' AND l.LOCK_MODE LIKE 'S%' LIMIT 1")
                .fetch_optional(&mut *moving).await?;
            if blocked.is_some() {
                return Ok::<_, sqlx::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    let early = tokio::select! {
        result = &mut write => Some(result),
        lock = waiting => {
            lock.expect("missing terminal lock")?;
            None
        }
    };
    moving.commit().await?;
    let status = match early {
        Some(status) => status,
        None => write.await,
    };
    sqlx::query("DELETE FROM pos_terminals WHERE business_id=1 AND id=?")
        .bind(terminal)
        .execute(&other)
        .await?;
    assert_eq!(early, None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn wrong_incoming_terminal_rolls_back_both_swap_legs() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    sqlx::query("UPDATE businesses SET currency='KWD' WHERE id=1")
        .execute(&pool)
        .await?;
    let leg = |kind: &str, currency: &str, terminal| {
        let amount = CurrencyAmount(1250);
        let mut draft = domain::draft(
            Input {
                branch_id: Some(2),
                terminal_id: Some(terminal),
                session_id: Some(22),
                currency: Some(currency.into()),
                r#type: Some(kind.into()),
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
        draft.swap_key = Some("rollback-swap".into());
        (draft, amount)
    };
    let legs = [leg("swap_out", "USD", 12), leg("swap_in", "KWD", 13)];
    assert!(matches!(
        infrastructure::swap(&pool, legs, None).await,
        Err(Failure::Missing("Terminal not found"))
    ));
    let counts = sqlx::query_as::<_, (i64, i64)>(
        "SELECT (SELECT COUNT(*) FROM pos_cash_movements),(SELECT COUNT(*) FROM pos_outbox)",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(counts, (0, 0));
    Ok(())
}
