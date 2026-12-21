use onion_pos_access::application::MemberLocationsService;
use onion_pos_cash_movements::register::SafeLocations;
use std::sync::Arc;

pub(super) struct Locations(pub Arc<MemberLocationsService>);

#[async_trait::async_trait]
impl SafeLocations for Locations {
    async fn location_belongs_to_business(
        &self,
        business: i64,
        location: i64,
    ) -> Result<bool, String> {
        self.0
            .location_belongs_to_business(business, location)
            .await
    }
}
