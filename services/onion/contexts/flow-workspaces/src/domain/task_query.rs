use super::fields::{normalize_value, Field};
use serde_json::Value;
pub const INVALID: &str = "Invalid field_filter";
pub const SORT: &str = "Tasks cannot be sorted by that field";
pub struct Clause {
    pub id: i64,
    pub op: String,
    pub values: Vec<String>,
    pub kind: String,
}
pub struct Query {
    pub clauses: Vec<Clause>,
    pub sort: Option<i64>,
    pub order: Option<Field>,
    pub types: Vec<String>,
}
impl Query {
    pub fn parse(types: &str, raw: &str, sort: &str) -> Result<Self, &'static str> {
        let mut kinds = vec![];
        if !types.trim().is_empty() {
            for kind in types.split(',').map(str::trim) {
                super::task_type(kind)?;
                kinds.push(kind.to_owned())
            }
        }
        let mut clauses = vec![];
        if !raw.trim().is_empty() {
            let items = serde_json::from_str::<Option<Vec<Value>>>(raw)
                .map_err(|_| INVALID)?
                .unwrap_or_default();
            if items.len() > 10 {
                return Err(INVALID);
            }
            for item in items {
                let key = &item["field_id"];
                let id = key
                    .as_i64()
                    .or_else(|| key.as_str()?.parse().ok())
                    .filter(|id| *id > 0)
                    .ok_or(INVALID)?;
                let op = item["op"].as_str().ok_or(INVALID)?.to_owned();
                let values = serde_json::from_value::<Vec<String>>(item["values"].clone())
                    .map_err(|_| INVALID)?;
                clauses.push(Clause {
                    id,
                    op,
                    values,
                    kind: String::new(),
                });
            }
        }
        let sort = sort
            .strip_prefix("field:")
            .map(|s| s.parse::<i64>().ok().filter(|v| *v > 0).ok_or(SORT))
            .transpose()?;
        Ok(Self {
            clauses,
            sort,
            order: None,
            types: kinds,
        })
    }
    pub fn resolve(&mut self, fields: &[Field]) -> Result<(), &'static str> {
        for clause in &mut self.clauses {
            let f = fields.iter().find(|f| f.id == clause.id).ok_or(INVALID)?;
            let kind = f.r#type.as_str();
            let multi = matches!(kind, "person" | "multi_select");
            let text = matches!(kind, "text" | "url");
            let values = &mut clause.values;
            let valid = match clause.op.as_str() {
                "eq" => !multi && values.len() == 1,
                "any" => (multi || kind == "select") && (1..=100).contains(&values.len()),
                "contains" => text && values.len() == 1 && !values[0].trim().is_empty(),
                "range" => {
                    matches!(kind, "date" | "number")
                        && values.len() == 2
                        && values.iter().any(|s| !s.is_empty())
                }
                _ => false,
            };
            if !valid {
                return Err(INVALID);
            }
            clause.kind = kind.into();
            for v in values {
                if text || (clause.op == "range" && v.is_empty()) {
                    continue;
                }
                let (mut one, mut many) = if multi {
                    (String::new(), vec![v.clone()])
                } else {
                    (v.clone(), vec![])
                };
                normalize_value(&f.name, kind, &f.options, &mut one, &mut many)
                    .map_err(|_| INVALID)?;
                *v = if multi {
                    many.pop().ok_or(INVALID)?
                } else {
                    one
                };
                if v.is_empty() {
                    return Err(INVALID);
                }
            }
        }
        if let Some(id) = self.sort {
            self.order = Some(
                fields
                    .iter()
                    .find(|f| f.id == id && !matches!(f.r#type.as_str(), "multi_select" | "person"))
                    .ok_or(SORT)?
                    .clone(),
            );
        }
        Ok(())
    }
}
