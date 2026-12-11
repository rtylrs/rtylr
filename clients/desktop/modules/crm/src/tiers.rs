//! Loyalty tiers (port of `shared/lib/tiers.ts`).

use gpui_kit::{rgb, Hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    Bronze,
    Silver,
    Gold,
    Platinum,
}

impl Tier {
    /// Highest first, the order the web's filters use.
    pub const DESC: [Tier; 4] = [Tier::Platinum, Tier::Gold, Tier::Silver, Tier::Bronze];

    pub fn name(self) -> &'static str {
        match self {
            Tier::Bronze => "Bronze",
            Tier::Silver => "Silver",
            Tier::Gold => "Gold",
            Tier::Platinum => "Platinum",
        }
    }

    pub fn color(self) -> Hsla {
        match self {
            Tier::Platinum => rgb(0xe879f9).into(),
            Tier::Gold => rgb(0xf59e0b).into(),
            Tier::Silver => rgb(0x94a3b8).into(),
            Tier::Bronze => rgb(0xb45309).into(),
        }
    }

    pub fn parse(value: &str) -> Option<Tier> {
        match value.trim().to_ascii_lowercase().as_str() {
            "bronze" => Some(Tier::Bronze),
            "silver" => Some(Tier::Silver),
            "gold" => Some(Tier::Gold),
            "platinum" => Some(Tier::Platinum),
            _ => None,
        }
    }

    pub fn next(self) -> Option<Tier> {
        match self {
            Tier::Bronze => Some(Tier::Silver),
            Tier::Silver => Some(Tier::Gold),
            Tier::Gold => Some(Tier::Platinum),
            Tier::Platinum => None,
        }
    }
}

/// Minimum points per tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub bronze: i64,
    pub silver: i64,
    pub gold: i64,
    pub platinum: i64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            bronze: 0,
            silver: 500,
            gold: 1000,
            platinum: 2500,
        }
    }
}

impl Thresholds {
    pub fn from_config(c: &rtylr_api::contracts::crm::loyalty::v1::LoyaltyConfig) -> Self {
        Self {
            bronze: c.bronze_min.0.max(0),
            silver: c.silver_min.0.max(0),
            gold: c.gold_min.0.max(0),
            platinum: c.platinum_min.0.max(0),
        }
    }

    pub fn min(&self, tier: Tier) -> i64 {
        match tier {
            Tier::Bronze => self.bronze,
            Tier::Silver => self.silver,
            Tier::Gold => self.gold,
            Tier::Platinum => self.platinum,
        }
    }

    pub fn tier_for(&self, points: i64) -> Tier {
        if points >= self.platinum {
            Tier::Platinum
        } else if points >= self.gold {
            Tier::Gold
        } else if points >= self.silver {
            Tier::Silver
        } else {
            Tier::Bronze
        }
    }
}

/// The backend's persisted tier wins; thresholds cover legacy rows.
pub fn customer_tier(points: i64, stored: &str, t: &Thresholds) -> Tier {
    Tier::parse(stored).unwrap_or_else(|| t.tier_for(points))
}

pub fn points_to_next_tier(points: i64, stored: &str, t: &Thresholds) -> Option<i64> {
    let next = customer_tier(points, stored, t).next()?;
    Some((t.min(next) - points).max(0))
}

#[cfg(test)]
mod tests {
    use super::{customer_tier, points_to_next_tier, Thresholds, Tier};

    #[test]
    fn stored_tier_wins_over_points() {
        let t = Thresholds::default();
        assert_eq!(customer_tier(10, "gold", &t), Tier::Gold);
        assert_eq!(customer_tier(1200, "", &t), Tier::Gold);
        assert_eq!(customer_tier(2500, "unknown", &t), Tier::Platinum);
    }

    #[test]
    fn next_tier_distance_never_negative() {
        let t = Thresholds::default();
        assert_eq!(points_to_next_tier(400, "", &t), Some(100));
        assert_eq!(points_to_next_tier(900, "silver", &t), Some(100));
        assert_eq!(points_to_next_tier(1500, "silver", &t), Some(0));
        assert_eq!(points_to_next_tier(3000, "", &t), None);
    }
}
