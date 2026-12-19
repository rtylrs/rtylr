use crate::wire::*;
use serde_json::{json, Value};
pub struct Edit {
    pub body: UpdateProductBody,
    pub present: Value,
}
impl Edit {
    pub fn merge(self, current: Product) -> CreateProductRequest {
        let f = self.body;
        let has = |name: &str| self.present.get(name).is_some();
        macro_rules! merge {
            ($($key:ident),*)=>{CreateProductRequest{
                $($key:if has(stringify!($key)){f.$key}else{current.$key},)*
                category_id:if has("category_id"){f.category_id}else{Some(current.category_id)},
                supplier_id:if has("supplier_id"){f.supplier_id}else{Some(current.supplier_id)},
                is_supply:if has("is_supply"){f.is_supply}else{Some(current.is_supply)},
                opening_warehouse_id:None,
            }}
        }
        merge!(
            name,
            sku,
            barcode,
            description,
            unit,
            cost_price,
            sale_price,
            low_stock_threshold,
            reorder_quantity,
            is_active,
            track_inventory,
            stock_quantity,
            brand_id,
            compare_at_price,
            tax_rate,
            currency,
            weight,
            weight_unit,
            length,
            width,
            height,
            dimension_unit,
            country_of_origin,
            hs_code,
            allow_backorder,
            lead_time_days,
            image_url
        )
    }
}
pub fn input_snapshot(p: &CreateProductRequest) -> Value {
    let mut v = json!({"category_id":p.category_id.unwrap_or_default(),"supplier_id":p.supplier_id.unwrap_or_default(),"name":p.name,"sku":p.sku,"barcode":p.barcode,"description":p.description,"unit":p.unit,"cost_price":p.cost_price,"sale_price":p.sale_price,"stock_quantity":p.stock_quantity,"low_stock_threshold":p.low_stock_threshold,"reorder_quantity":p.reorder_quantity,"is_active":p.is_active,"track_inventory":p.track_inventory,"brand_id":p.brand_id,"compare_at_price":p.compare_at_price,"tax_rate":p.tax_rate,"currency":p.currency,"weight":p.weight,"weight_unit":p.weight_unit,"length":p.length,"width":p.width,"height":p.height,"dimension_unit":p.dimension_unit,"country_of_origin":p.country_of_origin,"hs_code":p.hs_code,"allow_backorder":p.allow_backorder,"lead_time_days":p.lead_time_days,"is_supply":p.is_supply.unwrap_or_default(),"image_url":p.image_url});
    if let Some(id) = p.opening_warehouse_id {
        v["opening_warehouse_id"] = json!(id)
    }
    v
}
pub fn snapshot(p: &Product) -> Value {
    let mut v = input_snapshot(
        &Edit {
            body: Default::default(),
            present: Value::Null,
        }
        .merge(p.clone()),
    );
    v["id"] = json!(p.id);
    v["owner_id"] = json!(p.owner_id);
    v["business_id"] = json!(p.business_id);
    v["created_at"] = json!(p.created_at);
    v["updated_at"] = json!(p.updated_at);
    v
}
pub fn full(p: Product) -> FullProduct {
    FullProduct {
        id: p.id,
        owner_id: p.owner_id,
        business_id: p.business_id,
        category_id: p.category_id,
        supplier_id: p.supplier_id,
        name: p.name,
        sku: p.sku,
        barcode: p.barcode,
        description: p.description,
        unit: p.unit,
        cost_price: p.cost_price,
        sale_price: p.sale_price,
        stock_quantity: p.stock_quantity,
        low_stock_threshold: p.low_stock_threshold,
        reorder_quantity: p.reorder_quantity,
        is_active: p.is_active,
        track_inventory: p.track_inventory,
        brand_id: p.brand_id,
        compare_at_price: p.compare_at_price,
        tax_rate: p.tax_rate,
        currency: p.currency,
        weight: p.weight,
        weight_unit: p.weight_unit,
        length: p.length,
        width: p.width,
        height: p.height,
        dimension_unit: p.dimension_unit,
        country_of_origin: p.country_of_origin,
        hs_code: p.hs_code,
        allow_backorder: p.allow_backorder,
        lead_time_days: p.lead_time_days,
        is_supply: p.is_supply,
        image_url: p.image_url,
        created_at: p.created_at,
        updated_at: p.updated_at,
    }
}
pub fn suggestion(item: DashboardLowStockItem, reorder: f64) -> ReorderSuggestion {
    ReorderSuggestion {
        product_id: item.product_id,
        name: item.name,
        sku: item.sku,
        current_stock: item.current_stock,
        reorder_point: item.reorder_point,
        suggested_quantity: if reorder == 0. {
            item.reorder_point * 2.
        } else {
            reorder
        },
        confidence: "low".into(),
        ..Default::default()
    }
}
