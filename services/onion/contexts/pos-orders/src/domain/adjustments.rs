use super::resume::Failure;
use std::collections::HashSet;

pub enum Adjustment {
    Discount(Discount),
    Split(Vec<Vec<i64>>),
}

pub struct Discount {
    pub kind: &'static str,
    pub value: f64,
    pub reason: String,
    pub note: String,
}

impl Discount {
    pub fn new(kind: &str, value: f64, reason: &str, note: &str) -> Result<Self, Failure> {
        if value <= 0.0 {
            return Err(Failure::Invalid("Discount value must be positive"));
        }
        let kind = match kind {
            "fixed" => "fixed",
            "percentage" | "percent" | "pct" => "percentage",
            _ => return Err(Failure::Internal),
        };
        let (reason, note) = clean_reason(reason, note)?;
        Ok(Self {
            kind,
            value,
            reason,
            note,
        })
    }
    pub fn apply(
        &self,
        subtotal: f64,
        tax: f64,
        existing: f64,
        max: f64,
    ) -> Result<(f64, f64), Failure> {
        let amount = if self.kind == "percentage" {
            if self.value > max {
                return Err(Failure::Limit);
            }
            subtotal * self.value / 100.0
        } else {
            if subtotal <= 0.0 || self.value > subtotal * max / 100.0 {
                return Err(Failure::Limit);
            }
            self.value
        };
        let discount = existing + amount;
        Ok((discount, (subtotal + tax - discount).max(0.0)))
    }
}

pub fn clean_reason(reason: &str, note: &str) -> Result<(String, String), Failure> {
    let (reason, note) = (reason.trim(), note.trim());
    if reason.chars().count() > 255 {
        return Err(Failure::Invalid("A reason is at most 255 characters"));
    }
    if note.chars().count() > 1000 {
        return Err(Failure::Invalid("A note is at most 1000 characters"));
    }
    if reason == "other" && note.is_empty() {
        return Err(Failure::Invalid(
            "A note is required when the reason is Other",
        ));
    }
    Ok((reason.into(), note.into()))
}

pub fn partition(
    active: impl IntoIterator<Item = i64>,
    groups: &[Vec<i64>],
) -> Result<(), Failure> {
    let mut remaining: HashSet<_> = active.into_iter().collect();
    if groups.len() < 2
        || groups.iter().any(|group| {
            group.is_empty() || group.iter().any(|id| *id <= 0 || !remaining.remove(id))
        })
        || !remaining.is_empty()
    {
        return Err(Failure::Invalid(
            "Split groups must contain every active order item exactly once",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_reject_missing_extra_duplicate_and_empty_groups() {
        for groups in [
            vec![vec![1], vec![1, 2]],
            vec![vec![1], vec![3]],
            vec![vec![1, 2], vec![]],
            vec![vec![1], vec![2, 3]],
            vec![vec![1, 2]],
        ] {
            assert!(partition([1, 2], &groups).is_err());
        }
        assert!(partition([1, 2, 3], &[vec![2, 1], vec![3]]).is_ok());
    }
    #[test]
    fn discount_caps_each_application_and_keeps_tax_and_prior_discounts() {
        for kind in ["percentage", "percent", "pct"] {
            let d = Discount::new(kind, 25.0, " offer ", "").ok().unwrap();
            assert_eq!(d.apply(80.0, 8.0, 10.0, 25.0).ok(), Some((30.0, 58.0)));
            assert!(matches!(
                d.apply(80.0, 8.0, 10.0, 24.0),
                Err(Failure::Limit)
            ));
        }
        assert!(Discount::new("fixed", 1.0, " other ", " ").is_err());
        let d = Discount::new("fixed", 20.0, "other", "sale").ok().unwrap();
        assert_eq!(d.apply(80.0, 8.0, 70.0, 25.0).ok(), Some((90.0, 0.0)));
        assert!(matches!(d.apply(79.0, 8.0, 0.0, 25.0), Err(Failure::Limit)));
    }
}
