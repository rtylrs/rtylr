use super::follow_ups_tests::{person, read};
use super::*;
use axum::body::Body;
use serde_json::{json, Value};
use voxie_contracts::contracts::flow::task::v2::types::{CreateTaskRequest, UpdateTaskBody};

/// What "Add column" sent before board columns became statuses, cut to the column's 20 characters.
const CUT: &str = "var(--flow-neutral-f";
const REPAIR: &str = include_str!(
    "../../../../internal/modules/flow/sql/migration_20261225_flow_status_colour_repair.sql"
);
const OWNER: i64 = 749101;
const MEMBER: i64 = 749102;
const ONE: i64 = 7491;
const TWO: i64 = 7492;
/// In business 7491, inside workspace 749121.
const BOARD: i64 = 749111;
/// In business 7491. Somebody already picked its colours.
const PICKED: i64 = 749112;
/// In business 7492.
const ELSEWHERE: i64 = 749113;
const WORKSPACE: i64 = 749121;
const LABEL: i64 = 749131;

async fn workspaces() -> (sqlx::MySqlPool, Arc<Workspaces>) {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    sqlx::raw_sql(
        "DELETE FROM flow_status_templates WHERE business_id IN (7491,7492);
        DELETE FROM flow_statuses WHERE business_id IN (7491,7492);
        DELETE FROM flow_tasks WHERE business_id IN (7491,7492);
        DELETE FROM flow_project_columns WHERE project_id BETWEEN 749111 AND 749113;
        DELETE FROM flow_labels WHERE business_id IN (7491,7492);
        DELETE m FROM flow_project_members m JOIN flow_projects p ON p.id=m.project_id WHERE p.business_id IN (7491,7492);
        DELETE FROM flow_projects WHERE business_id IN (7491,7492);
        DELETE m FROM flow_workspace_members m JOIN flow_workspaces w ON w.id=m.workspace_id WHERE w.business_id IN (7491,7492);
        DELETE FROM flow_workspaces WHERE business_id IN (7491,7492);
        DELETE FROM authorization_business_members WHERE business_id IN (7491,7492);
        DELETE FROM user_provisioning_states WHERE user_id IN (749101,749102);
        DELETE FROM users WHERE id IN (749101,749102);
        DELETE FROM businesses WHERE id IN (7491,7492);
        INSERT INTO businesses(id,name,owner_id) VALUES(7491,'Colours one',749101),(7492,'Colours two',749102);
        INSERT INTO users(id,email,full_name,password_hash) VALUES
            (749101,'749101@gaps.test','Owner One','x'),(749102,'749102@gaps.test','Owner Two','x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES
            (749101,7491,'invitation','active'),(749102,7492,'invitation','active');
        INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES(7491,749102,'member','active');
        INSERT INTO flow_workspaces(id,owner_id,business_id,name,created_by) VALUES(749121,749101,7491,'Space',749101);
        INSERT INTO flow_workspace_members(workspace_id,user_id,role) VALUES(749121,749101,'admin');
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name,visibility) VALUES
            (749111,749121,749101,749101,7491,'Board','private'),(749112,0,749101,749101,7491,'Picked','private'),
            (749113,0,749102,749102,7492,'Elsewhere','private');
        INSERT INTO flow_labels(id,workspace_id,business_id,name,color) VALUES(749131,749121,7491,'Print','#ffffff');",
    )
    .execute(&db)
    .await
    .unwrap();
    (db.clone(), Arc::new(crate::tests::workspaces(&db)))
}

/// A status dated 2026-01-02, so that a changed updated_at shows.
async fn status(db: &sqlx::MySqlPool, business: i64, project: i64, name: &str, color: &str) -> i64 {
    sqlx::query(
        "INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,created_by,created_at,updated_at)
        VALUES(?,?,?,'active','in_progress',?,749101,'2026-01-02 03:04:05','2026-01-02 03:04:05')",
    )
    .bind(business)
    .bind(project)
    .bind(name)
    .bind(color)
    .execute(db)
    .await
    .unwrap()
    .last_insert_id() as i64
}

/// Every write that stores a Work colour.
#[derive(Clone, Copy, Debug)]
enum Write {
    StatusCreate,
    StatusUpdate,
    StatusTemplate,
    ColumnCreateV1,
    ColumnCreateV2,
    ColumnUpdateV1,
    ColumnUpdateV2,
    LabelCreateV1,
    LabelCreateV2,
    LabelUpdateV1,
    LabelUpdateV2,
    ProjectCreateV1,
    ProjectCreateV2,
    ProjectUpdateV1,
    ProjectUpdateV2,
    WorkspaceCreate,
    WorkspaceUpdate,
}

const WRITES: [Write; 17] = [
    Write::StatusCreate,
    Write::StatusUpdate,
    Write::StatusTemplate,
    Write::ColumnCreateV1,
    Write::ColumnCreateV2,
    Write::ColumnUpdateV1,
    Write::ColumnUpdateV2,
    Write::LabelCreateV1,
    Write::LabelCreateV2,
    Write::LabelUpdateV1,
    Write::LabelUpdateV2,
    Write::ProjectCreateV1,
    Write::ProjectCreateV2,
    Write::ProjectUpdateV1,
    Write::ProjectUpdateV2,
    Write::WorkspaceCreate,
    Write::WorkspaceUpdate,
];

async fn send(
    s: &Arc<Workspaces>,
    u: &AuthUser,
    write: Write,
    status: i64,
    color: &str,
) -> (StatusCode, Value) {
    let (state, user) = (State(s.clone()), Extension(u.clone()));
    let at = |id: i64| Path(id.to_string());
    let name = format!("{write:?} {}", color.len());
    let body = |fields: Value| {
        let mut all = json!({ "name": name, "color": color });
        all.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        Request::new(Body::from(all.to_string()))
    };
    let project = json!({
        "description": "-", "icon": "folder", "status": "active",
        "start_date": "2026-01-02", "due_date": "2026-02-03", "workspace_id": WORKSPACE.to_string(),
    });
    let on_board =
        json!({ "project_id": BOARD.to_string(), "workspace_id": WORKSPACE.to_string() });
    read(match write {
        Write::StatusCreate => {
            let fields = json!({ "project_id": BOARD.to_string(), "bucket": "active" });
            statuses::create(state, user, body(fields)).await
        }
        Write::StatusUpdate => {
            let fields = json!({ "bucket": "active" });
            statuses::update(state, user, at(status), body(fields)).await
        }
        Write::StatusTemplate => {
            let item = json!({ "name": "Done", "bucket": "done", "color": color });
            let request = Request::new(Body::from(json!({ "statuses": [item] }).to_string()));
            statuses::replace(state, user, request).await
        }
        Write::ColumnCreateV1 => columns::create::<false>(state, user, body(on_board)).await,
        Write::ColumnCreateV2 => columns::create::<true>(state, user, body(on_board)).await,
        Write::ColumnUpdateV1 => {
            columns::update::<false>(state, user, at(status), body(json!({}))).await
        }
        Write::ColumnUpdateV2 => {
            columns::update::<true>(state, user, at(status), body(json!({}))).await
        }
        Write::LabelCreateV1 => labels::create::<false>(state, user, body(on_board)).await,
        Write::LabelCreateV2 => labels::create::<true>(state, user, body(json!({}))).await,
        Write::LabelUpdateV1 => {
            labels::update::<false>(state, user, at(LABEL), body(json!({}))).await
        }
        Write::LabelUpdateV2 => {
            labels::update::<true>(state, user, at(LABEL), body(json!({}))).await
        }
        Write::ProjectCreateV1 => projects::create::<false>(state, user, body(project)).await,
        Write::ProjectCreateV2 => projects::create::<true>(state, user, body(project)).await,
        Write::ProjectUpdateV1 => {
            projects::update::<false>(state, user, at(BOARD), body(project)).await
        }
        Write::ProjectUpdateV2 => {
            projects::update::<true>(state, user, at(BOARD), body(project)).await
        }
        Write::WorkspaceCreate => create(state, user, body(project)).await,
        Write::WorkspaceUpdate => update(state, user, at(WORKSPACE), body(project)).await,
    })
    .await
}

/// How many rows of business 7491 hold this colour, in every table that these writes reach.
async fn stored(db: &sqlx::MySqlPool, color: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM (
            SELECT color FROM flow_statuses WHERE business_id=7491
            UNION ALL SELECT color FROM flow_status_templates WHERE business_id=7491
            UNION ALL SELECT color FROM flow_labels WHERE business_id=7491
            UNION ALL SELECT color FROM flow_projects WHERE business_id=7491
            UNION ALL SELECT color FROM flow_workspaces WHERE business_id=7491) c WHERE c.color=?",
    )
    .bind(color)
    .fetch_one(db)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn every_color_write_takes_20_characters_and_refuses_21() {
    let (db, s) = workspaces().await;
    let owner = person(ONE, OWNER, true, &[], &[]);
    let old = status(&db, ONE, BOARD, "Old", "#ffffff").await;
    let mut wrong = vec![];
    for write in WRITES {
        // Two bytes each: a limit in bytes would refuse the 20.
        for fits in ["c".repeat(20), "é".repeat(20)] {
            let (code, body) = send(&s, &owner, write, old, &fits).await;
            if code != StatusCode::OK || stored(&db, &fits).await == 0 {
                wrong.push(format!("{write:?} with 20: {code} {body}"));
            }
            sqlx::raw_sql(
                "UPDATE flow_statuses SET color='#ffffff' WHERE business_id=7491;
                DELETE FROM flow_status_templates WHERE business_id=7491;
                UPDATE flow_labels SET color='#ffffff' WHERE business_id=7491;
                UPDATE flow_projects SET color='#ffffff' WHERE business_id=7491;
                UPDATE flow_workspaces SET color='#ffffff' WHERE business_id=7491",
            )
            .execute(&db)
            .await
            .unwrap();
        }
        let (code, body) = send(&s, &owner, write, old, &"c".repeat(21)).await;
        let message = body["message"].as_str().unwrap_or_default();
        if code != StatusCode::BAD_REQUEST
            || !message.contains("color must be at most 20 characters")
            || !body["violations"].is_array()
        {
            wrong.push(format!("{write:?} with 21: {code} {body}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_color_that_fits_still_needs_permission_in_the_same_business() {
    let (db, s) = workspaces().await;
    let old = status(&db, ONE, BOARD, "Old", "#ffffff").await;
    let role = |permissions: &[&str]| person(ONE, MEMBER, false, permissions, &[]);
    let mut admin = role(&[]);
    if let Some(access) = &mut admin.effective_access {
        access.is_admin = true
    }
    let color = |write, user: AuthUser| {
        let s = s.clone();
        async move { send(&s, &user, write, old, "#123456").await.0 }
    };
    let (edit, manage) = (role(&["flow:projects:edit"]), role(&["flow:team:manage"]));
    let elsewhere = person(TWO, MEMBER, true, &[], &[]);

    assert_eq!(
        color(Write::StatusUpdate, admin).await,
        StatusCode::OK,
        "an admin"
    );
    assert_eq!(color(Write::StatusTemplate, manage).await, StatusCode::OK);
    for (write, user) in [
        (Write::StatusTemplate, role(&[])),
        (Write::ColumnUpdateV2, role(&[])),
        // May edit projects, but is not on this private one.
        (Write::ColumnUpdateV2, edit),
        // Owns the other business.
        (Write::ColumnUpdateV2, elsewhere),
    ] {
        assert_eq!(color(write, user).await, StatusCode::FORBIDDEN, "{write:?}");
    }
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn label_writes_require_team_management_in_the_current_business() {
    let (db, s) = workspaces().await;
    let role = |permissions: &[&str]| person(ONE, MEMBER, false, permissions, &[]);
    let viewer = role(&["flow:projects:view"]);
    let member = role(&["flow:tasks:edit"]);
    let mut admin = viewer.clone();
    admin.effective_access.as_mut().unwrap().is_admin = true;
    let owner = person(ONE, OWNER, true, &[], &[]);
    let manager = role(&["flow:team:manage"]);
    // Workspace membership must not override the active business.
    sqlx::query("INSERT INTO flow_workspace_members(workspace_id,user_id,role) VALUES(749121,749102,'member')")
        .execute(&db).await.unwrap();
    let elsewhere = person(TWO, MEMBER, true, &[], &[]);
    let remove = |u: AuthUser, id: i64| {
        let state = State(s.clone());
        async move {
            read(labels::delete::<true>(state, Extension(u), Path(id.to_string())).await)
                .await
                .0
        }
    };
    for user in [&viewer, &member, &elsewhere] {
        if user.business_id == ONE {
            let result = send(&s, user, Write::LabelCreateV2, 0, "#123456").await;
            assert_eq!(result.0, StatusCode::FORBIDDEN);
        }
        let result = send(&s, user, Write::LabelUpdateV2, 0, "#123456").await;
        assert_eq!(result.0, StatusCode::FORBIDDEN);
        assert_eq!(remove(user.clone(), LABEL).await, StatusCode::FORBIDDEN);
    }
    assert_eq!(stored(&db, "#123456").await, 0);
    for (i, user) in [owner, admin, manager].into_iter().enumerate() {
        let color = format!("#12345{i}");
        let result = send(&s, &user, Write::LabelCreateV2, 0, &color).await;
        assert_eq!(result.0, StatusCode::OK);
        let id =
            sqlx::query_scalar("SELECT id FROM flow_labels WHERE business_id=7491 AND color=?")
                .bind(&color)
                .fetch_one(&db)
                .await
                .unwrap();
        let result = send(&s, &user, Write::LabelUpdateV2, 0, &color).await;
        assert_eq!(result.0, StatusCode::OK);
        assert_eq!(remove(user, id).await, StatusCode::OK);
    }
}

#[test]
fn a_new_epic_color_is_limited_in_characters() {
    let prepare = |epic_color: String| {
        crate::domain::hierarchy::prepare(&mut CreateTaskRequest {
            task_type: "epic".into(),
            epic_color,
            ..Default::default()
        })
    };
    assert_eq!(prepare("é".repeat(20)), Ok(()));
    assert_eq!(
        prepare("c".repeat(21)),
        Err("epic_color must be at most 20 characters")
    );
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_changed_epic_color_is_limited_in_characters() {
    let (db, s) = workspaces().await;
    let epic = sqlx::query(
        "INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,task_type)
        VALUES(?,?,749101,7491,'Epic',749101,'epic')",
    )
    .bind(BOARD)
    .bind(WORKSPACE)
    .execute(&db)
    .await
    .unwrap()
    .last_insert_id() as i64;
    let caller = crate::domain::Caller::for_user(ONE, &person(ONE, OWNER, true, &[], &[]));
    let edit = |color: String| UpdateTaskBody {
        epic_color: Some(color),
        ..Default::default()
    };
    let (fits, long) = (edit("é".repeat(20)), edit("c".repeat(21)));
    assert!(s
        .store
        .edit_task(caller, epic, BOARD, &fits, false)
        .await
        .is_ok());
    assert!(s
        .store
        .edit_task(caller, epic, BOARD, &long, false)
        .await
        .is_err());
    let kept: String = sqlx::query_scalar("SELECT epic_color FROM flow_tasks WHERE id=?")
        .bind(epic)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(kept, "é".repeat(20));
}

/// Every status of the three projects: colour, then updated_at.
async fn colors(db: &sqlx::MySqlPool) -> Vec<(String, String, String)> {
    sqlx::query_as(
        "SELECT name,color,DATE_FORMAT(updated_at,'%Y-%m-%d') FROM flow_statuses
        WHERE business_id IN (7491,7492) ORDER BY id",
    )
    .fetch_all(db)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn repair_gives_only_the_cut_color_the_default_grey() {
    let (db, s) = workspaces().await;
    let (upper, shorter) = (CUT.to_uppercase(), &CUT[..19]);
    for (business, project, name, color) in [
        (ONE, BOARD, "Cut", CUT),
        (ONE, BOARD, "Hex", "#3b82f6"),
        (ONE, BOARD, "Other token", "var(--flow-info-fg)"),
        (ONE, BOARD, "Upper case", upper.as_str()),
        (ONE, BOARD, "Shorter", shorter),
        (ONE, PICKED, "Picked", "#ec4899"),
        (ONE, PICKED, "Cut too", CUT),
        (TWO, ELSEWHERE, "Cut elsewhere", CUT),
        (TWO, ELSEWHERE, "Hex elsewhere", "#22c55e"),
    ] {
        status(&db, business, project, name, color).await;
    }
    sqlx::query(
        "INSERT INTO flow_project_columns(project_id,workspace_id,name,color,created_by) VALUES(?,0,'Cut',?,749101)",
    )
    .bind(BOARD)
    .bind(CUT)
    .execute(&db)
    .await
    .unwrap();
    let mut expected = colors(&db).await;
    for row in &mut expected {
        assert_eq!(row.2, "2026-01-02");
        if row.1 == CUT {
            row.1 = "#6b7280".into()
        }
    }

    // Twice: a run that stops halfway starts the file again.
    for _ in 0..2 {
        sqlx::raw_sql(REPAIR).execute(&db).await.unwrap();
        assert_eq!(colors(&db).await, expected);
    }
    let kept: String =
        sqlx::query_scalar("SELECT color FROM flow_project_columns WHERE project_id=?")
            .bind(BOARD)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(kept, CUT);

    for (user, business, project, name, color) in [
        (OWNER, ONE, BOARD, "Cut", "#6b7280"),
        (OWNER, ONE, PICKED, "Picked", "#ec4899"),
        (MEMBER, TWO, ELSEWHERE, "Cut elsewhere", "#6b7280"),
    ] {
        let user = Extension(person(business, user, true, &[], &[]));
        let query = RawQuery(Some(format!("project_id={project}")));
        let (code, body) = read(statuses::list(State(s.clone()), user, query).await).await;
        assert_eq!(code, StatusCode::OK, "{body}");
        let found = body["statuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .unwrap();
        assert_eq!(found["color"], color, "{name}");
    }
}
