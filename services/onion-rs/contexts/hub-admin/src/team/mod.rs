pub mod api;
pub mod domain;
pub mod repo;
pub mod service;

pub use api::router;
pub use repo::TeamRepository;
pub use service::TeamService;

/// Deactivates app permissions still active for terminated employees.
/// Job name in Go: `team.terminated_access_reconciliation`.
pub async fn run_terminated_access_reconciliation(
    pool: &sqlx::mysql::MySqlPool,
) -> Result<(), String> {
    let repo = TeamRepository::new(pool.clone());
    let employees = repo.list_terminated_employees().await?;
    for (business_id, user_id) in employees {
        if business_id <= 0 || user_id <= 0 {
            continue;
        }
        let _ = repo
            .revoke_business_user_permissions(business_id, user_id)
            .await?;
    }
    Ok(())
}
