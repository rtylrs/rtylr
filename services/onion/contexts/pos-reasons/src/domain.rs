use std::collections::HashSet;

pub const KIND_VOID: &str = "void";
pub const KIND_REFUND: &str = "refund";
pub const KIND_DISCOUNT: &str = "discount";
pub const KIND_CASH: &str = "cash";
pub const KIND_WASTE: &str = "waste";
pub const KIND_STAFF_MEAL: &str = "staff_meal";
pub const KIND_CORRECTION: &str = "correction";

pub const MAX_REASONS: usize = 50;
pub const MAX_LABEL_LENGTH: usize = 120;

const REASON_OTHER: &str = "other";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReasonError {
    UnknownKind,
    TooManyReasons,
    ReasonShape,
    UnknownCode,
    LabelLength,
    DuplicateReason,
    VersionConflict,
    ReservedReason,
    Other(String),
}

impl std::fmt::Display for ReasonError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownKind => formatter.write_str("unknown reason list"),
            Self::TooManyReasons => formatter.write_str("a reason list holds at most 50 reasons"),
            Self::ReasonShape => {
                formatter.write_str("each reason needs a built-in code or a label, not both")
            }
            Self::UnknownCode => {
                formatter.write_str("that built-in reason does not belong to this list")
            }
            Self::LabelLength => formatter.write_str("a reason is at most 120 characters"),
            Self::DuplicateReason => formatter.write_str("a reason appears twice in the list"),
            Self::VersionConflict => {
                formatter.write_str("the reasons were saved by someone else since they were opened")
            }
            Self::ReservedReason => {
                formatter.write_str("other is always offered and needs no entry")
            }
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ReasonError {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reason {
    pub code: String,
    pub label: String,
}

#[derive(Debug, Clone, Default)]
pub struct List {
    pub kind: String,
    pub version: i64,
    pub reasons: Vec<Reason>,
}

#[derive(Debug, Clone, Default)]
pub struct SaveInput {
    pub business_id: i64,
    pub user_id: i64,
    pub kind: String,
    pub base_version: i64,
    pub reasons: Vec<Reason>,
}

fn builtin_codes(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        KIND_VOID => Some(&[
            "entered_by_mistake",
            "customer_changed_mind",
            "customer_left",
            "kitchen_problem",
        ]),
        KIND_REFUND => Some(&[
            "customer_complaint",
            "wrong_item",
            "quality_issue",
            "service_delay",
            "manager_decision",
        ]),
        KIND_DISCOUNT => Some(&[
            "regular_customer",
            "service_recovery",
            "promotion",
            "manager_offer",
        ]),
        KIND_CASH => Some(&[
            "small_purchase",
            "delivery_cost",
            "change_for_till",
            "count_correction",
        ]),
        KIND_WASTE => Some(&["expired", "damaged", "made_wrong", "sample"]),
        KIND_STAFF_MEAL => Some(&["shift_meal", "team_meal"]),
        KIND_CORRECTION => Some(&[
            "entered_by_mistake",
            "duplicate_entry",
            "wrong_amount",
            "wrong_item",
        ]),
        _ => None,
    }
}

pub fn known_kind(kind: &str) -> bool {
    builtin_codes(kind).is_some()
}

pub fn built_in(kind: &str) -> Vec<String> {
    builtin_codes(kind)
        .map(|codes| codes.iter().map(|code| (*code).to_string()).collect())
        .unwrap_or_default()
}

pub fn defaults(kind: &str) -> List {
    let reasons = builtin_codes(kind)
        .map(|codes| {
            codes
                .iter()
                .map(|code| Reason {
                    code: (*code).to_string(),
                    label: String::new(),
                })
                .collect()
        })
        .unwrap_or_default();
    List {
        kind: kind.to_string(),
        version: 0,
        reasons,
    }
}

pub fn normalize(kind: &str, reasons: &[Reason]) -> Result<Vec<Reason>, ReasonError> {
    let Some(codes) = builtin_codes(kind) else {
        return Err(ReasonError::UnknownKind);
    };
    if reasons.len() > MAX_REASONS {
        return Err(ReasonError::TooManyReasons);
    }
    let allowed: HashSet<&str> = codes.iter().copied().collect();
    let mut seen = HashSet::with_capacity(reasons.len());
    let mut normalized = Vec::with_capacity(reasons.len());
    for reason in reasons {
        let code = reason.code.trim();
        let label = reason.label.trim();
        if code.is_empty() == label.is_empty() {
            return Err(ReasonError::ReasonShape);
        }
        let key = if !code.is_empty() {
            if !allowed.contains(code) {
                return Err(ReasonError::UnknownCode);
            }
            format!("code:{code}")
        } else {
            if label.chars().count() > MAX_LABEL_LENGTH {
                return Err(ReasonError::LabelLength);
            }
            if label.eq_ignore_ascii_case(REASON_OTHER) {
                return Err(ReasonError::ReservedReason);
            }
            format!("label:{}", label.to_lowercase())
        };
        if !seen.insert(key) {
            return Err(ReasonError::DuplicateReason);
        }
        normalized.push(Reason {
            code: code.to_string(),
            label: label.to_string(),
        });
    }
    Ok(normalized)
}
