pub const CACHE_NAMESPACE: &str = "cache:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidationType {
    User,
    Business,
    Order,
    Product,
    Customer,
    Menu,
    Team,
    Config,
    Subscription,
    All,
}

impl InvalidationType {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "user" => Some(Self::User),
            "business" => Some(Self::Business),
            "order" => Some(Self::Order),
            "product" => Some(Self::Product),
            "customer" => Some(Self::Customer),
            "menu" => Some(Self::Menu),
            "team" => Some(Self::Team),
            "config" => Some(Self::Config),
            "subscription" => Some(Self::Subscription),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidationError {
    UnknownGroup,
    InvalidRequest,
}

fn parse_positive_id(id: &str) -> Option<i64> {
    id.parse::<i64>().ok().filter(|value| *value > 0)
}

pub fn patterns_for(kind: InvalidationType, id: &str) -> Vec<String> {
    match kind {
        InvalidationType::Team | InvalidationType::Config => {
            let Some(id) = parse_positive_id(id) else {
                return Vec::new();
            };
            let prefix = match kind {
                InvalidationType::Team => "team",
                InvalidationType::Config => "config",
                _ => unreachable!(),
            };
            vec![format!("{CACHE_NAMESPACE}business:{id}:{prefix}*")]
        }
        InvalidationType::All => vec![format!("{CACHE_NAMESPACE}*")],
        InvalidationType::Subscription => {
            let Some(id) = parse_positive_id(id) else {
                return Vec::new();
            };
            vec![
                format!("{CACHE_NAMESPACE}subscription:business:{id}"),
                format!("{CACHE_NAMESPACE}subscription:business:{id}:*"),
            ]
        }
        InvalidationType::User
        | InvalidationType::Business
        | InvalidationType::Order
        | InvalidationType::Product
        | InvalidationType::Customer
        | InvalidationType::Menu => {
            let Some(id) = parse_positive_id(id) else {
                return Vec::new();
            };
            let prefix = match kind {
                InvalidationType::User => "user",
                InvalidationType::Business => "business",
                InvalidationType::Order => "order",
                InvalidationType::Product => "product",
                InvalidationType::Customer => "customer",
                InvalidationType::Menu => "menu",
                _ => unreachable!(),
            };
            vec![format!("{CACHE_NAMESPACE}{prefix}:{id}:*")]
        }
    }
}

/// Validates an invalidation group request and returns the key patterns that
/// would be wiped. Mirrors the default groups registered by the legacy platform.
pub fn resolve_group_patterns(
    raw_type: &str,
    ids: &[String],
) -> Result<Vec<String>, InvalidationError> {
    let Some(kind) = InvalidationType::parse(raw_type) else {
        return Err(InvalidationError::UnknownGroup);
    };

    if ids.is_empty() {
        if kind == InvalidationType::All {
            return Ok(patterns_for(kind, ""));
        }
        return Err(InvalidationError::InvalidRequest);
    }

    let mut patterns = Vec::new();
    for id in ids {
        let group_patterns = patterns_for(kind.clone(), id);
        if group_patterns.is_empty() {
            return Err(InvalidationError::InvalidRequest);
        }
        patterns.extend(group_patterns);
    }
    Ok(patterns)
}
