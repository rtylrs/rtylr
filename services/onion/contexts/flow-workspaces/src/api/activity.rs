use super::*;
use crate::domain::{task_initials, Caller};
use voxie_contracts::contracts::flow::task::v2::types::GetTaskActivityResponse;

pub(super) async fn readable<const V2: bool>(
    s: &Workspaces,
    u: &AuthUser,
    raw: &str,
) -> Result<(Caller, i64), Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("task_id", raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(s, u).await?, u);
    let allowed = if V2 {
        s.store.task_visible(c, id).await
    } else {
        s.store.task_member(c, id).await.unwrap_or(false)
    };
    if !allowed {
        return Err(denied());
    }
    Ok((c, id))
}
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (c, id) = readable::<V2>(&s, &u, &raw).await?;
    let mut activity = s
        .store
        .task_history(c.business, id)
        .await
        .map_err(|_| failure("Failed to get task activity"))?;
    let mut names = std::collections::HashMap::new();
    for a in &mut activity {
        if a.user_id <= 0 {
            continue;
        }
        let name = match names.entry(a.user_id) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let (name, email) = s
                    .identity
                    .member_contact(c.business, a.user_id)
                    .await
                    .map_err(|_| failure("Failed to get task activity"))?
                    .unwrap_or_default();
                e.insert(if name.is_empty() { email } else { name })
            }
        };
        a.actor_name.clone_from(name);
        a.actor_initials = task_initials(name);
    }
    Ok(json_response(
        StatusCode::OK,
        &GetTaskActivityResponse { activity },
    ))
}
