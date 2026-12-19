use crate::{
    domain::Edit,
    infrastructure::{writes::Error, Store},
    wire::*,
};
use onion_platform::auth::AuthUser;
use serde_json::json;

#[tokio::test]
#[ignore = "isolated ERP schema"]
async fn product_edits_preserve_omitted_fields_and_sync_explicit_stock() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/products").await?;
    let s = Store(pool.clone());
    let u = AuthUser {
        user_id: 7,
        business_id: 1,
        ..Default::default()
    };
    let mut f = CreateProductRequest {
        name: "Cinnamon".into(),
        sku: "SP1".into(),
        barcode: "007".into(),
        image_url: "image.png".into(),
        track_inventory: true,
        is_active: true,
        is_supply: Some(true),
        stock_quantity: 2.5,
        cost_price: 2.,
        low_stock_threshold: 3.,
        category_id: Some(99),
        ..Default::default()
    };
    assert!(matches!(
        s.create(1, &u, f.clone()).await,
        Err(Error::Reference)
    ));
    f.category_id = None;
    let id = s.create(1, &u, f).await.unwrap();
    assert!(matches!(
        s.get(2, Some(id), None).await,
        Err(sqlx::Error::RowNotFound)
    ));
    assert_eq!(s.get(1, None, Some("007")).await?.stock_quantity, 2.5);
    assert_eq!(s.dashboard(1).await?.inventory_value, 5.);
    assert_eq!(s.reorder(1).await?.suggestions[0].suggested_quantity, 6.);
    let edit = |present| Edit {
        body: UpdateProductBody {
            name: "Spice".into(),
            sku: "SP1".into(),
            ..Default::default()
        },
        present,
    };
    s.modify(1, &u, id, Some(edit(json!({"name":"Spice","sku":"SP1"}))))
        .await
        .unwrap();
    let p = s.get(1, Some(id), None).await?;
    assert!(p.is_supply && p.track_inventory);
    assert_eq!(p.stock_quantity, 2.5);
    assert_eq!(
        s.list(1, "SP1", 0, 1, 50).await?.products[0].image_url,
        "image.png"
    );
    s.modify(
        1,
        &u,
        id,
        Some(edit(
            json!({"name":"Spice","sku":"SP1","image_url":"","stock_quantity":0}),
        )),
    )
    .await
    .unwrap();
    let results = s.list(1, "", 0, 1, 50).await?;
    assert_eq!(results.products[0].stock_quantity, 0.);
    assert!(results.products[0].image_url.is_empty());
    assert!(matches!(
        s.modify(2, &u, id, None).await,
        Err(Error::Missing)
    ));
    s.modify(1, &u, id, None).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM erp_outbox WHERE business_id=1 AND subject_type='product'"
        )
        .fetch_one(&pool)
        .await?,
        4
    );
    Ok(())
}
