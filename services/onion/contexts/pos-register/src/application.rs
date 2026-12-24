use crate::infrastructure::Catalog;
use onion_erp_suppliers::{
    application::SupplierService,
    domain::SupplierInput,
    named::{self, NameLock},
};
use onion_platform::tenant::TenantResolver;
use onion_pos_orders::application::{resume::Gate, Orders};
use std::sync::Arc;
use voxie_contracts::contracts::pos::supplier::v1::types::RegisterSupplier;

pub struct Register {
    pub tenant: Arc<dyn TenantResolver>,
    pub orders: Orders,
    pub gate: Arc<Gate>,
    pub catalog: Catalog,
}
impl Register {
    pub async fn add_customer(
        &self,
        b: i64,
        owner: i64,
        mut customer: Customer,
        marketing_opt_in: bool,
    ) -> sqlx::Result<Customer> {
        customer.id = self
            .catalog
            .create_contact(b, owner, &customer, marketing_opt_in)
            .await?;
        self.orders
            .backplane
            .invalidate(&[
                format!("cache:customer:{b}:*"),
                format!("crm:dashboard:{b}|domain=v2"),
            ])
            .await;
        Ok(customer)
    }
    /// Finds the business's active supplier of that name or adds it, under
    /// the same name lock as a Register entry naming a new supplier.
    pub async fn find_or_create(
        &self,
        b: i64,
        name: &str,
        phone: &str,
    ) -> Result<(RegisterSupplier, bool), String> {
        let input = SupplierInput {
            name: name.into(),
            phone: phone.into(),
            is_active: true,
            ..Default::default()
        };
        input.validate()?;
        let mut lock = NameLock::acquire(&self.catalog.0, b, name)
            .await
            .map_err(|e| e.to_string())?;
        let found = named::find_or_add(lock.connection(), b, name, phone).await;
        let _ = lock.release().await;
        let (id, name, phone, created) = found.map_err(|e| e.to_string())?;
        if created {
            self.orders
                .backplane
                .invalidate(&[SupplierService::cache_scope_pattern(b)])
                .await;
        }
        Ok((RegisterSupplier { id, name, phone }, created))
    }
}
use voxie_contracts::contracts::pos::customer::v1::types::Customer;
