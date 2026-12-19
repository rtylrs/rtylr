use super::{OrderObserver, Orders};
use crate::domain::{PricedLine, PublicSale};
use std::collections::HashMap;
use voxie_contracts::contracts::pos::orders::v1::types::{
    CreatePublicOrderRequest, CreatePublicOrderResponse,
};

pub struct Product {
    pub name: String,
    pub price: f64,
    pub tax: f64,
    pub available: Option<f64>,
}
pub enum Failure {
    Unavailable,
    Stock(String),
    Internal,
}

impl Orders {
    pub async fn checkout(
        &self,
        req: &CreatePublicOrderRequest,
        observer: &dyn OrderObserver,
    ) -> Result<CreatePublicOrderResponse, Failure> {
        let business = req.owner_id;
        let location = req.location_id.unwrap_or_default();
        if !self
            .repository
            .checkout_allowed(business, location, req.table_id.unwrap_or_default())
            .await
            .map_err(|_| Failure::Internal)?
        {
            return Err(Failure::Internal);
        }
        let mut products = HashMap::new();
        for item in &req.items {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                products.entry(item.menu_item_id)
            {
                let product = self
                    .repository
                    .product(business, location, item.menu_item_id)
                    .await
                    .map_err(|_| Failure::Internal)?
                    .ok_or(Failure::Unavailable)?;
                entry.insert(product);
            }
        }
        let sale = price(req, &products)?;
        let (order_id, order_number, public_token) = self
            .commit_public_sale(&sale)
            .await
            .map_err(|_| Failure::Internal)?;
        let pager_token = observer
            .menu_ticket(
                business,
                order_id,
                req.fulfillment_mode.as_deref().unwrap_or_default(),
            )
            .await;
        self.repository.after_checkout(&sale, order_id).await;
        if req.crm_opt_in == Some(true) {
            self.backplane
                .invalidate(&[format!("cache:customer:{business}:*")])
                .await;
        }
        let payment_redirect_url = self.repository.payment_redirect(business, location).await;
        Ok(CreatePublicOrderResponse {
            order_id,
            order_number,
            public_token,
            pager_token,
            payment_redirect_url,
            status: "pending".into(),
        })
    }
}

fn price<'a>(
    req: &'a CreatePublicOrderRequest,
    products: &HashMap<i64, Product>,
) -> Result<PublicSale<'a>, Failure> {
    let mut requested = HashMap::<i64, f64>::new();
    let mut lines = Vec::with_capacity(req.items.len());
    for item in &req.items {
        let id = item.menu_item_id;
        let product = products.get(&id).ok_or(Failure::Unavailable)?;
        *requested.entry(id).or_default() += item.quantity;
        lines.push(PricedLine {
            menu_item_id: id,
            name: product.name.clone(),
            price: product.price,
            tax_rate: product.tax,
            quantity: item.quantity,
            notes: item.notes.clone(),
        });
    }
    for line in &lines {
        let id = line.menu_item_id;
        if products[&id]
            .available
            .is_some_and(|stock| stock < requested[&id])
        {
            return Err(Failure::Stock(line.name.clone()));
        }
    }
    Ok(PublicSale {
        request: req,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxie_contracts::contracts::pos::orders::v1::types::PublicOrderItemInput;
    #[test]
    fn duplicate_lines_share_stock_and_ignore_client_prices() {
        let item = PublicOrderItemInput {
            menu_item_id: 8,
            quantity: 1.5,
            unit_price: 0.01,
            name: "untrusted".into(),
            ..Default::default()
        };
        let req = CreatePublicOrderRequest {
            items: vec![item.clone(), item],
            ..Default::default()
        };
        let mut products = HashMap::from([(
            8,
            Product {
                name: "Tea".into(),
                price: 4.0,
                tax: 10.0,
                available: Some(2.0),
            },
        )]);
        assert!(matches!(price(&req,&products),Err(Failure::Stock(name)) if name=="Tea"));
        products.get_mut(&8).unwrap().available = Some(3.0);
        let sale = price(&req, &products).ok().unwrap();
        assert_eq!(sale.totals().0, 12.0);
        assert_eq!(sale.lines[0].name, "Tea");
    }
}
