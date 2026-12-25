use crate::{
    domain::{Error, Line, MISSING_INGREDIENT},
    wire::{Recipe, RecipeLine},
};
use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder};
pub struct Store(pub MySqlPool);
#[cfg(test)]
mod tests;
async fn current(conn: &mut MySqlConnection, b: i64, product_id: i64) -> Result<Recipe, Error> {
    let mut recipe = Recipe {
        product_id,
        ..Default::default()
    };
    let Some((id,version,updated))=sqlx::query_as::<_,(i64,i64,Option<String>)>("SELECT id,CAST(version AS SIGNED),DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ') FROM erp_recipes WHERE business_id=? AND product_id=? ORDER BY version DESC LIMIT 1").bind(b).bind(product_id).fetch_optional(&mut *conn).await? else{return Ok(recipe)};
    recipe.version = version;
    recipe.updated_at = updated.unwrap_or_default();
    let rows=sqlx::query_as::<_,(i64,Option<String>,Option<String>,Option<bool>,f64)>(
        "SELECT l.ingredient_product_id,p.name,p.unit,p.track_inventory,CAST(l.quantity AS DOUBLE)
        FROM erp_recipe_lines l LEFT JOIN erp_products p ON p.business_id=l.business_id AND p.id=l.ingredient_product_id
        WHERE l.business_id=? AND l.recipe_id=? ORDER BY l.position").bind(b).bind(id).fetch_all(conn).await?;
    for (ingredient_product_id, name, unit, tracks, quantity) in rows {
        recipe.lines.push(RecipeLine {
            ingredient_product_id,
            ingredient_name: name.unwrap_or_default(),
            ingredient_unit: unit.unwrap_or_default(),
            ingredient_tracks_inventory: tracks.unwrap_or_default(),
            quantity,
        });
    }
    Ok(recipe)
}
const LATEST:&str=" AND r.version=(SELECT MAX(v.version) FROM erp_recipes v WHERE v.business_id=r.business_id AND v.product_id=r.product_id)";
impl Store {
    pub async fn get(&self, b: i64, product: i64) -> Result<Recipe, Error> {
        let mut conn = self.0.acquire().await?;
        sqlx::query("SELECT id FROM erp_products WHERE business_id=? AND id=?")
            .bind(b)
            .bind(product)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or(Error::Missing)?;
        current(&mut conn, b, product).await
    }
    pub(crate) async fn save(
        &self,
        b: i64,
        actor: i64,
        product: i64,
        base: i64,
        items: &[Line],
    ) -> Result<Recipe, Error> {
        let mut tx = self.0.begin().await?;
        // Lock in stock-writer order before taking a snapshot of the recipe graph.
        let mut lock = QueryBuilder::<MySql>::new("SELECT id FROM erp_products WHERE business_id=");
        lock.push_bind(b).push(" AND id IN (").push_bind(product);
        for item in items {
            lock.push(",").push_bind(item.id);
        }
        lock.push(") ORDER BY id FOR UPDATE");
        let ids = lock.build_query_scalar::<i64>().fetch_all(&mut *tx).await?;
        if !ids.contains(&product) {
            return Err(Error::Missing);
        }
        if ids.len() != items.len() + 1 {
            return Err(MISSING_INGREDIENT);
        }
        let version=sqlx::query_scalar::<_,i64>("SELECT CAST(COALESCE(MAX(version),0) AS SIGNED) FROM erp_recipes WHERE business_id=? AND product_id=?").bind(b).bind(product).fetch_one(&mut *tx).await?;
        if base != version {
            return Err(Error::Conflict);
        }
        if !items.is_empty() {
            let used=format!("SELECT 1 FROM erp_recipe_lines l JOIN erp_recipes r ON r.business_id=l.business_id AND r.id=l.recipe_id WHERE l.business_id=? AND l.ingredient_product_id=? {LATEST} LIMIT 1");
            if sqlx::query(sqlx::AssertSqlSafe(used.as_str()))
                .bind(b)
                .bind(product)
                .fetch_optional(&mut *tx)
                .await?
                .is_some()
            {
                return Err(Error::Invalid(
                    "the product is an ingredient of another recipe",
                ));
            }
            let mut nested=QueryBuilder::<MySql>::new("SELECT 1 FROM erp_recipes r JOIN erp_recipe_lines l ON l.business_id=r.business_id AND l.recipe_id=r.id WHERE r.business_id=");
            nested.push_bind(b).push(" AND r.product_id IN (");
            let mut ids = nested.separated(",");
            for item in items {
                ids.push_bind(item.id);
            }
            nested.push(")").push(LATEST).push(" LIMIT 1");
            if nested.build().fetch_optional(&mut *tx).await?.is_some() {
                return Err(Error::Invalid("an ingredient has its own recipe"));
            }
        }
        if version != 0 || !items.is_empty() {
            let recipe=sqlx::query("INSERT INTO erp_recipes(business_id,product_id,version,created_by) VALUES(?,?,?,?)").bind(b).bind(product).bind(version+1).bind(actor).execute(&mut *tx).await?.last_insert_id();
            let lines = items.iter().enumerate().collect::<Vec<_>>();
            for batch in lines.chunks(500) {
                QueryBuilder::<MySql>::new("INSERT INTO erp_recipe_lines(business_id,recipe_id,ingredient_product_id,quantity,position) ")
                    .push_values(batch, |mut row, (position, item)| {
                        let n = item.thousandths;
                        row.push_bind(b)
                            .push_bind(recipe)
                            .push_bind(item.id)
                            .push_bind(format!("{}.{:03}", n / 1000, n % 1000))
                            .push_bind(*position as i32);
                    })
                    .build()
                    .execute(&mut *tx)
                    .await?;
            }
        }
        let recipe = current(&mut tx, b, product).await?;
        tx.commit().await?;
        Ok(recipe)
    }
}
