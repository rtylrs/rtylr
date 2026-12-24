use std::future::Future;
use std::time::{Duration, Instant};

/// How long a membership verified by the access check may answer for the rest of
/// the same request. Slow handlers go back to the database.
const VERIFIED_FOR: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
struct VerifiedMembership {
    business_id: i64,
    user_id: i64,
    at: Instant,
}

tokio::task_local! {
    static VERIFIED: VerifiedMembership;
}

/// Runs `future` knowing that the user was just read as the owner or an active
/// member of an active business.
pub async fn with_verified_membership<F: Future>(
    business_id: i64,
    user_id: i64,
    future: F,
) -> F::Output {
    let verified = VerifiedMembership {
        business_id,
        user_id,
        at: Instant::now(),
    };
    VERIFIED.scope(verified, future).await
}

/// Whether this request already verified exactly this membership. Always false
/// outside the request, including in tasks it spawned.
pub fn membership_verified(business_id: i64, user_id: i64) -> bool {
    VERIFIED
        .try_with(|verified| {
            verified.business_id == business_id
                && verified.user_id == user_id
                && verified.at.elapsed() < VERIFIED_FOR
        })
        .unwrap_or(false)
}

#[async_trait::async_trait]
pub trait TenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub async fn active_users(
    pool: &sqlx::MySqlPool,
    business: i64,
) -> sqlx::Result<Vec<(i64, String, String)>> {
    sqlx::query_as("SELECT u.id,COALESCE(u.full_name,''),u.email FROM users u JOIN businesses b ON b.id=? AND COALESCE(b.is_active,TRUE)=TRUE
        WHERE b.owner_id=u.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id AND m.status='active')
        ORDER BY COALESCE(u.full_name,''),u.id").bind(business).fetch_all(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn membership_is_verified_only_for_the_same_pair_inside_the_request() {
        assert!(!membership_verified(1, 7));
        with_verified_membership(1, 7, async {
            assert!(membership_verified(1, 7));
            assert!(!membership_verified(2, 7));
            assert!(!membership_verified(1, 8));
            assert!(!tokio::spawn(async { membership_verified(1, 7) })
                .await
                .unwrap());
        })
        .await;
        assert!(!membership_verified(1, 7));
    }

    #[tokio::test]
    async fn an_old_verification_is_not_reused() {
        let verified = VerifiedMembership {
            business_id: 1,
            user_id: 7,
            at: Instant::now() - VERIFIED_FOR,
        };
        VERIFIED
            .scope(verified, async { assert!(!membership_verified(1, 7)) })
            .await;
    }
}
