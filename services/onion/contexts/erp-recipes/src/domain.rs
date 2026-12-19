use std::collections::HashSet;
#[derive(Debug)]
pub enum Error {
    Missing,
    Conflict,
    Invalid(&'static str),
    Storage(sqlx::Error),
}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Storage(e)
    }
}
pub const MISSING_INGREDIENT: Error = Error::Invalid("ingredient not found");
const QUANTITY: Error =
    Error::Invalid("ingredient quantity must be above zero with at most three decimals");
pub struct Line {
    pub id: i64,
    pub thousandths: i64,
}
pub fn lines(product: i64, input: Vec<crate::wire::SaveRecipeLine>) -> Result<Vec<Line>, Error> {
    let mut lines = Vec::with_capacity(input.len());
    for item in input {
        let n = (item.quantity * 1000.).round() as i64;
        if n as f64 / 1000. != item.quantity {
            return Err(QUANTITY);
        }
        lines.push(Line {
            id: item.ingredient_product_id,
            thousandths: n,
        });
    }
    if lines.len() > 100 {
        return Err(Error::Invalid("recipe has too many lines"));
    }
    let mut seen = HashSet::new();
    for line in &lines {
        if line.id <= 0 {
            return Err(MISSING_INGREDIENT);
        }
        if !(1..=99_999_999_999_999).contains(&line.thousandths) {
            return Err(QUANTITY);
        }
        if line.id == product {
            return Err(Error::Invalid(
                "a product cannot be an ingredient of itself",
            ));
        }
        if !seen.insert(line.id) {
            return Err(Error::Invalid("an ingredient is listed twice"));
        }
    }
    Ok(lines)
}
