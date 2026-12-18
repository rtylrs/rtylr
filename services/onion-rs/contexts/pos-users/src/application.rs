use crate::{
    domain::{check_pin, Cashier, Failure},
    infrastructure::Users,
};
use onion_platform::{auth::AuthUser, authorization::APP_POS, backplane::Backplane};
use onion_pos_access::application::MemberLocationsService;
use std::sync::Arc;
use voxie_contracts::contracts::pos::user::v1::types::{
    CreatePOSUserRequest, UpdatePOSUserRequest,
};

pub struct Roster {
    pub access: Arc<MemberLocationsService>,
    pub repository: Users,
    pub backplane: Arc<Backplane>,
}
async fn hash(pin: String) -> Result<String, Failure> {
    tokio::task::spawn_blocking(move || onion_pos_manager::domain::hash_pin(&pin))
        .await
        .map_err(|_| Failure::Storage)?
        .map_err(|_| Failure::Storage)
}
impl Roster {
    pub async fn management(&self, user: &AuthUser) -> Option<i64> {
        if !user.has_app_permission(APP_POS, "pos:employees:manage")
            || !user.has_any_app_scope(APP_POS)
        {
            return None;
        }
        self.access
            .resolve_business_id(user.business_id, user.user_id)
            .await
            .ok()
            .filter(|b| *b > 0)
    }
    async fn changed(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:pos_users:{b}:*")])
            .await;
    }
    pub async fn create(
        &self,
        b: i64,
        actor: i64,
        input: CreatePOSUserRequest,
    ) -> Result<i64, Failure> {
        if input.name.trim().is_empty() || input.pin.is_empty() {
            return Err(Failure::Invalid);
        }
        check_pin(&input.pin)?;
        let user = input.user_id.filter(|n| *n > 0).ok_or(Failure::Invalid)?;
        let location = input
            .location_id
            .filter(|n| *n > 0)
            .ok_or(Failure::Invalid)?;
        if !self
            .access
            .user_belongs_to_business(b, user)
            .await
            .map_err(|_| Failure::Storage)?
        {
            return Err(Failure::User);
        }
        if !self
            .access
            .location_belongs_to_business(b, location)
            .await
            .map_err(|_| Failure::Storage)?
        {
            return Err(Failure::Location);
        }
        let cashier = Cashier {
            user,
            location,
            name: input.name,
            hourly_rate: input.hourly_rate,
        };
        let id = self
            .repository
            .create(b, actor, cashier, hash(input.pin).await?)
            .await
            .map_err(|_| Failure::Storage)?;
        self.changed(b).await;
        Ok(id)
    }
    pub async fn update(&self, b: i64, input: UpdatePOSUserRequest) -> Result<(), Failure> {
        let id = input.id.ok_or(Failure::Invalid)?;
        let pin = if input.pin.is_empty() {
            None
        } else {
            check_pin(&input.pin)?;
            Some(hash(input.pin).await?)
        };
        self.repository
            .update(
                b,
                id,
                &input.name,
                input.is_active,
                input.hourly_rate,
                pin.as_deref(),
            )
            .await
            .map_err(|_| Failure::Storage)?;
        self.changed(b).await;
        Ok(())
    }
    pub async fn deactivate(&self, b: i64, id: i64) -> Result<(), Failure> {
        self.repository
            .deactivate(b, id)
            .await
            .map_err(|_| Failure::Storage)?;
        self.changed(b).await;
        Ok(())
    }
}
