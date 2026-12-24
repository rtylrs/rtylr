use crate::{
    domain::{lines, Error},
    infrastructure::Store,
    wire::{Recipe, SaveRecipeBody},
};
use std::sync::Arc;
pub struct Recipes {
    pub tenant: Arc<dyn onion_platform::tenant::TenantResolver>,
    pub store: Store,
}
impl Recipes {
    pub async fn save(
        &self,
        b: i64,
        actor: i64,
        product: i64,
        input: SaveRecipeBody,
    ) -> Result<Recipe, Error> {
        let items = lines(product, input.lines)?;
        self.store
            .save(b, actor, product, input.base_version, &items)
            .await
    }
}
