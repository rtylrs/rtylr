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
    /// The order's discounts after this one, and its total. All the order's
    /// discounts together stay within `max` percent of the subtotal, so
    /// several discounts cannot add up past the limit.
    pub fn apply(
        &self,
        subtotal: f64,
        tax: f64,
        existing: f64,
        max: f64,
    ) -> Result<(f64, f64), Failure> {
        let amount = if self.kind == "percentage" {
            subtotal * self.value / 100.0
        } else {
            if subtotal <= 0.0 {
                return Err(Failure::Limit);
            }
            self.value
        };
        // Half a cent of slack for the rounding of stored amounts.
        if existing + amount > subtotal * max / 100.0 + 0.005 {
            return Err(Failure::Limit);
        }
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
    fn discount_caps_all_the_order_discounts_together_and_keeps_tax() {
        for kind in ["percentage", "percent", "pct"] {
            let d = Discount::new(kind, 20.0, " offer ", "").ok().unwrap();
            assert_eq!(d.apply(80.0, 8.0, 0.0, 25.0).ok(), Some((16.0, 72.0)));
            assert_eq!(d.apply(80.0, 8.0, 4.0, 25.0).ok(), Some((20.0, 68.0)));
            // A second discount may not take the order past the limit.
            assert!(matches!(d.apply(80.0, 8.0, 4.5, 25.0), Err(Failure::Limit)));
            assert!(matches!(d.apply(80.0, 8.0, 0.0, 19.0), Err(Failure::Limit)));
            // A limit of 0 allows no discount.
            assert!(matches!(d.apply(80.0, 8.0, 0.0, 0.0), Err(Failure::Limit)));
        }
        assert!(Discount::new("fixed", 1.0, " other ", " ").is_err());
        let d = Discount::new("fixed", 20.0, "other", "sale").ok().unwrap();
        assert_eq!(d.apply(80.0, 8.0, 0.0, 25.0).ok(), Some((20.0, 68.0)));
        assert!(matches!(
            d.apply(80.0, 8.0, 0.01, 25.0),
            Err(Failure::Limit)
        ));
        assert!(matches!(d.apply(79.0, 8.0, 0.0, 25.0), Err(Failure::Limit)));
        assert!(matches!(d.apply(0.0, 0.0, 0.0, 100.0), Err(Failure::Limit)));
    }
}
