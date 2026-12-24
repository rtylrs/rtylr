use crate::infrastructure::Catalog;
use onion_erp_suppliers::{application::SupplierService, domain::SupplierInput};
use onion_platform::tenant::TenantResolver;
use onion_pos_orders::application::{resume::Gate, Orders};
use std::sync::Arc;
use voxie_contracts::contracts::pos::supplier::v1::types::RegisterSupplier;

pub struct Register {
    pub tenant: Arc<dyn TenantResolver>,
    pub orders: Orders,
    pub gate: Arc<Gate>,
    pub catalog: Catalog,
    pub suppliers: Arc<SupplierService>,
}
impl Register {
    pub async fn add_customer(
        &self,
        b: i64,
        owner: i64,
        mut customer: Customer,
    ) -> sqlx::Result<Customer> {
        customer.id = self.catalog.create_contact(b, owner, &customer).await?;
        self.orders
            .backplane
            .invalidate(&[
                format!("cache:customer:{b}:*"),
                format!("crm:dashboard:{b}|domain=v2"),
            ])
            .await;
        Ok(customer)
    }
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
        if let Some(row) = self
            .catalog
            .find_supplier(b, name)
            .await
            .map_err(|e| e.to_string())?
        {
            return Ok((row, false));
        }
        let id = self.suppliers.create_supplier(b, &input).await?;
        self.orders
            .backplane
            .invalidate(&[SupplierService::cache_scope_pattern(b)])
            .await;
        Ok((
            RegisterSupplier {
                id,
                name: input.name,
                phone: input.phone,
            },
            true,
        ))
    }
}
use voxie_contracts::contracts::pos::customer::v1::types::Customer;
