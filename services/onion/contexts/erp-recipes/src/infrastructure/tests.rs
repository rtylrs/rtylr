use super::*;
use crate::{domain::lines, wire::SaveRecipeLine};

#[test]
fn quantity_and_line_boundaries() {
    let item = |id, quantity| SaveRecipeLine {
        ingredient_product_id: id,
        quantity,
    };
    for invalid in [0., -1., 0.0001, 100_000_000_000.] {
        assert!(lines(1, vec![item(2, invalid)]).is_err());
    }
    assert!(lines(1, vec![item(1, 1.)]).is_err());
    assert!(lines(1, vec![item(2, 1.), item(2, 1.)]).is_err());
    assert_eq!(lines(1, vec![item(2, 0.001)]).unwrap()[0].thousandths, 1);
    assert!(lines(1, (2..103).map(|id| item(id, 1.)).collect()).is_err());
}

#[tokio::test]
#[ignore = "isolated recipe database"]
async fn concurrent_edits_nesting_and_removed_ingredients() -> sqlx::Result<()> {
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/recipes").await?;
    sqlx::raw_sql("CREATE TABLE erp_products(id BIGINT PRIMARY KEY,business_id BIGINT,name TEXT,unit TEXT,track_inventory BOOLEAN);
    CREATE TABLE erp_recipes(id BIGINT AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,product_id BIGINT,version INT,created_by BIGINT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,UNIQUE(business_id,product_id,version));
    CREATE TABLE erp_recipe_lines(business_id BIGINT,recipe_id BIGINT,ingredient_product_id BIGINT,quantity DECIMAL(14,3),position INT);
    INSERT INTO erp_products VALUES(1,7,'Soup',NULL,NULL),(2,7,'Stock','l',1),(3,7,'Salt',NULL,0),(4,8,'Other',NULL,NULL)").execute(&pool).await?;
    let s = Store(pool.clone());
    let ingredient = |id| {
        [Line {
            id,
            thousandths: 125,
        }]
    };
    assert_eq!(s.save(7, 10, 1, 0, &[]).await.unwrap().version, 0);
    assert!(matches!(s.get(8, 1).await, Err(Error::Missing)));
    assert!(matches!(
        s.save(7, 10, 1, 0, &ingredient(4)).await,
        Err(Error::Invalid(_))
    ));
    let stock = ingredient(2);
    let (a, b) = tokio::join!(s.save(7, 10, 1, 0, &stock), s.save(7, 11, 1, 0, &stock));
    assert!(matches!(
        (a, b),
        (Ok(_), Err(Error::Conflict)) | (Err(Error::Conflict), Ok(_))
    ));
    assert!(matches!(
        s.save(7, 10, 2, 0, &ingredient(3)).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        s.save(7, 10, 3, 0, &ingredient(1)).await,
        Err(Error::Invalid(_))
    ));
    sqlx::query("DELETE FROM erp_products WHERE id=2")
        .execute(&pool)
        .await?;
    let recipe = s.get(7, 1).await.unwrap();
    assert_eq!(recipe.lines[0].quantity, 0.125);
    assert!(recipe.lines[0].ingredient_name.is_empty());
    assert_eq!(s.save(7, 10, 1, 1, &[]).await.unwrap().version, 2);
    assert!(s.save(7, 10, 3, 0, &ingredient(1)).await.is_ok());
    Ok(())
}
